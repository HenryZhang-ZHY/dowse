//! Keeping dowse up to date, for every window: while the app runs it asks
//! GitHub for the latest release a day after the last answer (unless turned
//! off, and only in builds the release workflow made), offers a newer one in
//! the status bar, installs it over the running version, and restarts into
//! it. The work is in [`dowse_core::engine::update`].

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use semver::Version;

use nsh_core::prelude::*;

use crate::state::app::{Dialog, SearchApp};
use crate::state::work::{act, background, spawn_detached};
use crate::state::{hub, tasks, updates, windows};
use dowse_core::app::format;
use dowse_core::engine::config::ConfigDir;
use dowse_core::engine::update::client::Client;
use dowse_core::engine::update::install::{self, Installation, Progress};
use dowse_core::engine::update::release::{Release, Source, current_version};
use dowse_core::engine::update::state::UpdateState;
use dowse_core::launch;

/// The first scheduled look after starting, once windows have opened.
const FIRST_CHECK: Duration = Duration::from_secs(15);
/// How often the schedule sees whether a look is due.
const SCHEDULE_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Whether the release workflow built this program, telling it so with
/// `DOWSE_RELEASE`. Only those look for updates on their own: a build from
/// source is as new as its source.
const RELEASED_BUILD: bool = option_env!("DOWSE_RELEASE").is_some();

/// How installing the newer release goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Install {
    Idle,
    Running(Progress),
    Failed(String),
    /// Installed; a restart runs it.
    Done(Version),
}

#[derive(Clone, Copy)]
pub struct UpdateHub {
    place: Stored<Place>,
    state: Signal<UpdateState>,
    checking: Signal<bool>,
    /// Why the last look failed.
    check_error: Signal<Option<String>>,
    install: Signal<Install>,
    /// Stops the install running.
    cancel: Stored<Arc<AtomicBool>>,
    /// The installed version is being started, and this one quits once it has.
    restarting: Signal<bool>,
}

/// What stays the same while the app runs.
#[derive(Clone)]
struct Place {
    file: PathBuf,
    /// Set when the update file could not be read, so it is never overwritten.
    locked: bool,
    /// Where downloads are unpacked.
    work_dir: PathBuf,
    /// Where the running program is installed, or why it cannot be updated.
    installation: Result<Installation, String>,
}

impl UpdateHub {
    pub fn new(config: &ConfigDir) -> Self {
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
        let hub = Self {
            place: stored(Place {
                file: config.update_file(),
                locked,
                work_dir: config.updates_dir(),
                installation,
            }),
            state: signal(state),
            checking: signal(false),
            check_error: signal(None),
            install: signal(Install::Idle),
            cancel: stored(Arc::default()),
            restarting: signal(false),
        };
        spawn(async move {
            timer(FIRST_CHECK).await;
            loop {
                act(|| hub.check_if_due());
                timer(SCHEDULE_INTERVAL).await;
            }
        });
        hub
    }

    // ----- reading ---------------------------------------------------------------

    /// The release to suggest: newer than this one, and not skipped.
    pub fn offer(self) -> Option<Release> {
        self.state
            .with(|state| state.offer(&current_version()).cloned())
    }

    /// The latest release when it is newer than this one, skipped or not.
    pub fn newer(self) -> Option<Release> {
        self.state
            .with(|state| state.newer_than(&current_version()).cloned())
    }

    /// Whether dowse looks for updates on its own: the `updates.check` setting.
    pub fn automatic(self) -> bool {
        hub().settings().updates.check()
    }

    pub fn checking(self) -> bool {
        self.checking.get()
    }

    pub fn check_error(self) -> Option<String> {
        self.check_error.get()
    }

    pub fn checked_at(self) -> Option<SystemTime> {
        self.state.with(UpdateState::checked_at)
    }

    pub fn install_state(self) -> Install {
        self.install.get()
    }

    /// Why an update cannot be installed here, if it cannot.
    pub fn cannot_install(self) -> Option<String> {
        self.place.with(|place| place.installation.clone().err())
    }

    pub fn restarting(self) -> bool {
        self.restarting.get()
    }

    // ----- changing ----------------------------------------------------------------

    /// Turn looking for updates on its own on or off, and look now when
    /// turned on and a look is due.
    pub fn set_automatic(self, automatic: bool) -> Result<(), String> {
        let mut settings = hub().settings();
        settings.updates.check = (!automatic).then_some(false);
        hub()
            .set_settings(settings)
            .map_err(|error| format!("Could not save the settings: {error:#}"))?;
        self.check_if_due();
        Ok(())
    }

    /// Stop offering the newer release.
    pub fn skip(self) {
        if let Some(release) = self.newer() {
            log::info!("skipping dowse {}", release.version);
            self.state
                .update(|state| state.skipped = Some(release.version));
            self.save();
        }
    }

    fn save(self) {
        let place = self.place.get();
        if place.locked {
            return;
        }
        if let Err(error) = self.state.with(|state| state.save(&place.file)) {
            log::warn!("could not save the update file: {error:#}");
        }
    }

    // ----- looking -------------------------------------------------------------------

    /// Do a scheduled look when one is due. A failed one is tried again on
    /// the next round of the schedule.
    fn check_if_due(self) {
        if RELEASED_BUILD
            && self.automatic()
            && !self.place.with(|place| place.locked)
            && self.state.with(|state| state.is_due(SystemTime::now()))
        {
            self.check();
        }
    }

    /// Ask GitHub for the latest release, on a thread of its own.
    pub fn check(self) {
        if self.checking() {
            return;
        }
        self.checking.set(true);
        self.check_error.set(None);
        let mut state = self.state.get();
        let (sender, receiver) = async_channel::bounded(1);
        std::thread::Builder::new()
            .name("update check".into())
            .spawn(move || {
                let client = Client::new(Source::github());
                let result =
                    dowse_core::engine::update::check(&client, &mut state, SystemTime::now())
                        .map(|()| state)
                        .map_err(|error| format!("{error:#}"));
                sender.send_blocking(result).ok();
            })
            .expect("a thread for the update check");
        spawn_detached(async move {
            let result = receiver
                .recv()
                .await
                .unwrap_or_else(|_| Err("the check stopped unexpectedly".into()));
            act(|| self.checked(result));
        });
    }

    fn checked(self, result: Result<UpdateState, String>) {
        self.checking.set(false);
        match result {
            Ok(answer) => {
                // What the user chose while GitHub was being asked stands.
                self.state.update(|state| {
                    *state = UpdateState {
                        skipped: state.skipped.take(),
                        ..answer
                    }
                });
                self.save();
                match self.newer() {
                    Some(release) => log::info!("dowse {} is available", release.version),
                    None => log::info!("dowse {} is up to date", current_version()),
                }
            }
            Err(error) => {
                log::warn!("could not look for updates: {error}");
                self.check_error.set(Some(error));
            }
        }
    }

    // ----- installing ------------------------------------------------------------------

    /// Download the newer release and install it over this one, on a thread
    /// of its own.
    pub fn install(self) {
        if matches!(self.install_state(), Install::Running(_) | Install::Done(_)) {
            return;
        }
        let Some(release) = self.newer() else {
            return;
        };
        let place = self.place.get();
        let installation = match place.installation {
            Ok(installation) => installation,
            Err(error) => {
                self.install.set(Install::Failed(error));
                return;
            }
        };
        log::info!(
            "installing dowse {} over {}",
            release.version,
            current_version()
        );
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel.replace(cancel.clone());
        self.install.set(Install::Running(Progress::Downloading {
            done: 0,
            total: None,
        }));

        enum Message {
            Progress(Progress),
            Finished(Result<(), String>),
        }
        let (sender, receiver) = async_channel::unbounded();
        let work_dir = place.work_dir.join(&release.tag);
        let version = release.version.clone();
        let stop = cancel.clone();
        std::thread::Builder::new()
            .name("update install".into())
            .spawn(move || {
                let client = Client::new(Source::github());
                let result = install::install(
                    &client,
                    &release,
                    &installation,
                    &work_dir,
                    &stop,
                    |progress| {
                        sender.send_blocking(Message::Progress(progress)).ok();
                    },
                )
                .map_err(|error| format!("{error:#}"));
                sender.send_blocking(Message::Finished(result)).ok();
            })
            .expect("a thread for the update");
        spawn_detached(async move {
            let result = loop {
                match receiver.recv().await {
                    Ok(Message::Progress(progress)) => {
                        self.install.set(Install::Running(progress));
                    }
                    Ok(Message::Finished(result)) => break result,
                    Err(_) => break Err("the update stopped unexpectedly".into()),
                }
            };
            self.install.set(match result {
                Ok(()) => {
                    log::info!("installed dowse {version}; it runs after a restart");
                    Install::Done(version)
                }
                Err(error) if cancel.load(Ordering::Relaxed) => {
                    log::info!("the update was cancelled ({error})");
                    Install::Idle
                }
                Err(error) => {
                    log::warn!("could not install dowse {version}: {error}");
                    Install::Failed(error)
                }
            });
        });
    }

    pub fn cancel_install(self) {
        self.cancel
            .with(|cancel| cancel.store(true, Ordering::Relaxed));
    }

    /// Quit, starting the installed version to take over with the same
    /// windows. Refused while clones or pulls run, which quitting would cut off.
    pub fn restart(self) -> Result<(), String> {
        if self.restarting() {
            return Ok(());
        }
        let program = self.place.get().installation?.program();
        if tasks().keeps_app_running() {
            return Err(
                "Clones or pulls are running. Restart once they finish, or cancel them first."
                    .into(),
            );
        }
        windows().save_now();
        let in_background = windows().count() == 0;
        log::info!("restarting into {}", program.display());
        self.restarting.set(true);
        spawn_detached(async move {
            // Starting a program just written can take seconds on Windows
            // while it is scanned for viruses; the windows stay
            // responsive meanwhile.
            let started =
                background(move || launch::start_taking_over(&program, in_background)).await;
            match started {
                Ok(()) => crate::system::quit(),
                Err(error) => {
                    log::warn!("could not start the new version: {error}");
                    act(|| {
                        self.restarting.set(false);
                        self.install.set(Install::Failed(format!(
                            "Could not start the new version: {error}"
                        )));
                    });
                }
            }
        });
        Ok(())
    }
}

impl SearchApp {
    /// Look for an update now, showing what is found.
    pub fn check_for_updates(self) {
        updates().check();
        self.show_dialog(Dialog::Updates);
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
pub fn automatic_note() -> &'static str {
    if !RELEASED_BUILD {
        "This build is from source, so dowse does not look for updates on its own."
    } else if updates().automatic() {
        "dowse looks for updates once a day. Turn it off in Help > Check for Updates \
         Automatically, or with `dowse settings set updates.check false`."
    } else {
        "dowse does not look for updates on its own. Turn it on in Help > Check for Updates \
         Automatically."
    }
}
