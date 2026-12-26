//! Keeping dowse up to date, for every window: while the app runs it asks
//! GitHub for the latest release a day after the last answer (unless turned
//! off, and only in builds the release workflow made), offers a newer one in
//! the status bar, installs it over the running version, and restarts into
//! it. The work is in [`dowse::engine::update`].

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use crate::entity::*;
use semver::Version;

use crate::state::app::{Dialog, SearchApp};
use crate::state::hub::RepoHub;
use crate::state::tasks::TaskHub;
use crate::state::windows::Windows;
use dowse::app::format;
use dowse::engine::settings::UpdateSettings;
use dowse::engine::update::client::Client;
use dowse::engine::update::install::{self, Installation, Progress};
use dowse::engine::update::release::{Edition, Release, Source, current_version};
use dowse::engine::update::state::UpdateState;
use dowse::launch;

/// The first scheduled look after starting, once windows have opened.
const FIRST_CHECK: Duration = Duration::from_secs(15);
/// How often the schedule sees whether a look is due.
const SCHEDULE_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Whether the release workflow built this program, telling it so with
/// `DOWSE_RELEASE`. Only those look for updates on their own: a build from
/// source is as new as its source.
const RELEASED_BUILD: bool = option_env!("DOWSE_RELEASE").is_some();

/// The archives this program updates itself from.
pub const EDITION: Edition = Edition::Nsh;

/// How installing the newer release goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Install {
    Idle,
    Running(Progress),
    Failed(String),
    /// Installed; a restart runs it.
    Done(Version),
}

pub struct UpdateHub {
    file: PathBuf,
    /// Where downloads are unpacked.
    work_dir: PathBuf,
    state: UpdateState,
    /// Set when the update file could not be read, so it is never overwritten.
    locked: bool,
    current: Version,
    /// Where the running program is installed, or why it cannot be updated.
    installation: Result<Installation, String>,
    checking: bool,
    /// Why the last look failed.
    check_error: Option<String>,
    install: Install,
    cancel: Arc<AtomicBool>,
    /// The installed version is being started, and this one quits once it has.
    restarting: bool,
    _schedule: Task<()>,
}

struct GlobalUpdates(Entity<UpdateHub>);

impl UpdateHub {
    pub fn init(cx: &mut App) {
        let config = Windows::config(cx);
        let (state, locked) = match UpdateState::load(&config.update_file()) {
            Ok(state) => (state, false),
            Err(error) => {
                log::warn!("not looking for updates: {error:#}");
                (UpdateState::default(), true)
            }
        };
        let installation = std::env::current_exe()
            .map_err(|error| format!("cannot tell where dowse is installed: {error}"))
            .and_then(|exe| Installation::detect(&exe).map_err(|error| format!("{error:#}")));
        match &installation {
            Ok(installation) => installation.remove_leftovers(),
            Err(error) => log::info!("updates cannot be installed: {error}"),
        }
        std::fs::remove_dir_all(config.updates_dir()).ok();
        let hub = cx.new(|cx| Self {
            file: config.update_file(),
            work_dir: config.updates_dir(),
            state,
            locked,
            current: current_version(),
            installation,
            checking: false,
            check_error: None,
            install: Install::Idle,
            cancel: Arc::default(),
            restarting: false,
            _schedule: Self::schedule(cx),
        });
        cx.set_global(GlobalUpdates(hub));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global(|global: &GlobalUpdates| global.0.clone())
    }

    // ----- reading ---------------------------------------------------------------

    /// The release to suggest: newer than this one, and not skipped.
    pub fn offer(&self) -> Option<&Release> {
        self.state.offer(&self.current)
    }

    /// The latest release when it is newer than this one, skipped or not.
    pub fn newer(&self) -> Option<&Release> {
        self.state.newer_than(&self.current)
    }

    pub fn current(&self) -> &Version {
        &self.current
    }

    /// Whether dowse looks for updates on its own: the `updates.check` setting.
    pub fn automatic(cx: &App) -> bool {
        RepoHub::global(cx).read(cx).settings().updates.check()
    }

    pub fn checking(&self) -> bool {
        self.checking
    }

    pub fn check_error(&self) -> Option<&str> {
        self.check_error.as_deref()
    }

    pub fn checked_at(&self) -> Option<SystemTime> {
        self.state.checked_at()
    }

    pub fn install_state(&self) -> &Install {
        &self.install
    }

    /// Why an update cannot be installed here, if it cannot.
    pub fn cannot_install(&self) -> Option<&str> {
        self.installation.as_ref().err().map(String::as_str)
    }

    // ----- changing ----------------------------------------------------------------

    /// Turn looking for updates on its own on or off, and look now when
    /// turned on and a look is due.
    pub fn set_automatic(automatic: bool, cx: &mut App) -> Result<(), String> {
        let settings = UpdateSettings {
            check: (!automatic).then_some(false),
        };
        RepoHub::global(cx)
            .update(cx, |hub, cx| hub.set_update_settings(settings, cx))
            .map_err(|error| format!("Could not save the settings: {error:#}"))?;
        Self::global(cx).update(cx, |this, cx| {
            if this.is_due(cx) {
                this.check(cx);
            }
            cx.notify();
        });
        Ok(())
    }

    /// Stop offering the newer release.
    pub fn skip(&mut self, cx: &mut Context<Self>) {
        if let Some(release) = self.newer() {
            log::info!("skipping dowse {}", release.version);
            self.state.skipped = Some(release.version.clone());
            self.save();
            cx.notify();
        }
    }

    fn save(&self) {
        if self.locked {
            return;
        }
        if let Err(error) = self.state.save(&self.file) {
            log::warn!("could not save the update file: {error:#}");
        }
    }

    // ----- looking -------------------------------------------------------------------

    fn schedule(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.timer(FIRST_CHECK).await;
            loop {
                let alive = this.update(cx, |this, cx| {
                    if this.is_due(cx) {
                        this.check(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
                cx.timer(SCHEDULE_INTERVAL).await;
            }
        })
    }

    /// Whether a scheduled look is due. A failed one is tried again on the
    /// next round of the schedule.
    fn is_due(&self, cx: &App) -> bool {
        RELEASED_BUILD
            && Self::automatic(cx)
            && !self.locked
            && !self.checking
            && self.state.is_due(SystemTime::now())
    }

    /// Ask GitHub for the latest release, on a thread of its own.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        self.check_error = None;
        cx.notify();
        let mut state = self.state.clone();
        let (sender, receiver) = async_channel::bounded(1);
        std::thread::Builder::new()
            .name("update check".into())
            .spawn(move || {
                let client = Client::new(Source::github());
                let result = dowse::engine::update::check(&client, &mut state, SystemTime::now())
                    .map(|()| state)
                    .map_err(|error| format!("{error:#}"));
                sender.send_blocking(result).ok();
            })
            .expect("a thread for the update check");
        cx.spawn(async move |this, cx| {
            let result = receiver
                .recv()
                .await
                .unwrap_or_else(|_| Err("the check stopped unexpectedly".into()));
            this.update(cx, |this, cx| this.checked(result, cx)).ok();
        })
        .detach();
    }

    fn checked(&mut self, result: Result<UpdateState, String>, cx: &mut Context<Self>) {
        self.checking = false;
        match result {
            Ok(answer) => {
                // What the user chose while GitHub was being asked stands.
                self.state = UpdateState {
                    skipped: self.state.skipped.clone(),
                    ..answer
                };
                self.save();
                match self.newer() {
                    Some(release) => log::info!("dowse {} is available", release.version),
                    None => log::info!("dowse {} is up to date", self.current),
                }
            }
            Err(error) => {
                log::warn!("could not look for updates: {error}");
                self.check_error = Some(error);
            }
        }
        cx.notify();
    }

    // ----- installing ------------------------------------------------------------------

    /// Download the newer release and install it over this one, on a thread
    /// of its own.
    pub fn install(&mut self, cx: &mut Context<Self>) {
        if matches!(self.install, Install::Running(_) | Install::Done(_)) {
            return;
        }
        let Some(release) = self.newer().cloned() else {
            return;
        };
        let installation = match &self.installation {
            Ok(installation) => installation.clone(),
            Err(error) => {
                self.install = Install::Failed(error.clone());
                cx.notify();
                return;
            }
        };
        log::info!("installing dowse {} over {}", release.version, self.current);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = cancel.clone();
        self.install = Install::Running(Progress::Downloading {
            done: 0,
            total: None,
        });
        cx.notify();

        enum Message {
            Progress(Progress),
            Finished(Result<(), String>),
        }
        let (sender, receiver) = async_channel::unbounded();
        let work_dir = self.work_dir.join(&release.tag);
        let version = release.version.clone();
        std::thread::Builder::new()
            .name("update install".into())
            .spawn(move || {
                let client = Client::new(Source::github());
                let result = install::install(
                    &client,
                    &release,
                    EDITION,
                    &installation,
                    &work_dir,
                    &cancel,
                    |progress| {
                        sender.send_blocking(Message::Progress(progress)).ok();
                    },
                )
                .map_err(|error| format!("{error:#}"));
                sender.send_blocking(Message::Finished(result)).ok();
            })
            .expect("a thread for the update");
        cx.spawn(async move |this, cx| {
            let result = loop {
                match receiver.recv().await {
                    Ok(Message::Progress(progress)) => {
                        let alive = this.update(cx, |this, cx| {
                            this.install = Install::Running(progress);
                            cx.notify();
                        });
                        if alive.is_err() {
                            return;
                        }
                    }
                    Ok(Message::Finished(result)) => break result,
                    Err(_) => break Err("the update stopped unexpectedly".into()),
                }
            };
            this.update(cx, |this, cx| {
                this.install = match result {
                    Ok(()) => {
                        log::info!("installed dowse {version}; it runs after a restart");
                        Install::Done(version)
                    }
                    Err(error) if this.cancel.load(Ordering::Relaxed) => {
                        log::info!("the update was cancelled ({error})");
                        Install::Idle
                    }
                    Err(error) => {
                        log::warn!("could not install dowse {version}: {error}");
                        Install::Failed(error)
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn cancel_install(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn restarting(&self) -> bool {
        self.restarting
    }

    /// Quit, starting the installed version to take over with the same
    /// windows. Refused while clones or pulls run, which quitting would cut off.
    pub fn restart(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.restarting {
            return Ok(());
        }
        let program = match &self.installation {
            Ok(installation) => installation.program(),
            Err(error) => return Err(error.clone()),
        };
        if TaskHub::keeps_app_running(cx) {
            return Err(
                "Clones or pulls are running. Restart once they finish, or cancel them first."
                    .into(),
            );
        }
        Windows::save_now(cx);
        let background = Windows::count(cx) == 0;
        log::info!("restarting into {}", program.display());
        self.restarting = true;
        cx.notify();
        // Starting a program just written can take seconds on Windows while
        // it is scanned for viruses; the windows stay responsive meanwhile.
        let start = cx.background_spawn(move || launch::start_taking_over(&program, background));
        cx.spawn(async move |this, cx| match start.await {
            Ok(()) => cx.update(|_| crate::system::quit()),
            Err(error) => {
                log::warn!("could not start the new version: {error}");
                this.update(cx, |this, cx| {
                    this.restarting = false;
                    this.install =
                        Install::Failed(format!("Could not start the new version: {error}"));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        Ok(())
    }
}

impl SearchApp {
    /// Look for an update now, showing what is found.
    pub fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        UpdateHub::global(cx).update(cx, |hub, cx| hub.check(cx));
        self.show_dialog(Dialog::Updates, cx);
    }
}

pub fn progress_text(progress: &Progress) -> String {
    match progress {
        Progress::Downloading {
            done,
            total: Some(total),
        } if *total > 0 => format!("{}%", done * 100 / total),
        Progress::Downloading { done, .. } => format::kilobytes(done / 1024),
        Progress::Unpacking => "unpacking".into(),
        Progress::Installing => "installing".into(),
    }
}

/// Whether dowse looks on its own, and where to change it.
pub fn automatic_note(cx: &App) -> &'static str {
    if !RELEASED_BUILD {
        "This build is from source, so dowse does not look for updates on its own."
    } else if UpdateHub::automatic(cx) {
        "dowse looks for updates once a day. Turn it off in Help > Check for Updates \
         Automatically, or with `dowse settings set updates.check false`."
    } else {
        "dowse does not look for updates on its own. Turn it on in Help > Check for Updates \
         Automatically."
    }
}
