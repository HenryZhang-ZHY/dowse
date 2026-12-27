//! The app's windows: opening them on a workspace, restoring them from the
//! last session, carrying out command-line requests, and remembering them
//! for next time.

use std::path::{Path, PathBuf};

use nsh_core::prelude::*;

use crate::state::app::{SearchApp, TabsOpening};
use crate::state::frames::FrameId;
use crate::state::work::act;
use crate::state::{devtools, frames, hub, remote, tasks};
use dowse_core::engine::config::ConfigDir;
use dowse_core::engine::repo;
use dowse_core::engine::session::{CloneDefaults, Session, WindowSession};
use dowse_core::launch::Command;

/// What a new window, or a window switching workspaces, opens.
#[derive(Clone, Debug)]
pub enum Opening {
    /// An untitled workspace over these repository ids.
    Untitled {
        repos: Vec<String>,
        scope: Vec<String>,
    },
    /// A saved workspace file.
    Saved(PathBuf),
}

impl Opening {
    pub fn empty() -> Self {
        Self::Untitled {
            repos: Vec::new(),
            scope: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Windows {
    next_id: Stored<usize>,
    config: Stored<ConfigDir>,
    /// Recent workspaces and their scopes. Its windows are rebuilt from the
    /// open windows on every save.
    session: Signal<Session>,
    /// Set when the session could not be read, so it is never overwritten.
    session_locked: bool,
    /// Counts the requests to write the session down.
    saves: Signal<u64>,
    /// Problems found while starting, for the first window to show.
    startup_errors: Stored<Vec<String>>,
    /// Open windows, the most recently focused last.
    open: Stored<Vec<SearchApp>>,
}

impl Windows {
    /// No windows yet, with what the last session left in `config`. The
    /// first to open tells of `startup_errors`.
    pub fn new(config: ConfigDir, mut startup_errors: Vec<String>) -> Self {
        let (session, session_locked) = match Session::load(&config.session_file()) {
            Ok(session) => (session, false),
            Err(error) => {
                startup_errors.insert(
                    0,
                    format!("{error:#}. Open windows will not be remembered until it is fixed."),
                );
                (Session::default(), true)
            }
        };
        let windows = Self {
            next_id: stored(1),
            config: stored(config),
            session: signal(session),
            session_locked,
            saves: signal(0),
            startup_errors: stored(startup_errors),
            open: stored(Vec::new()),
        };
        // Once for all that a change asked to save.
        effect(move || {
            if windows.saves.get() > 0 {
                act(|| windows.save_now());
            }
        });
        windows
    }

    // ----- starting ------------------------------------------------------------

    /// Bring back the last session's windows, then carry out `command`. In
    /// the background, for the command line, open none.
    pub fn start(self, command: Command) {
        if command == Command::Background {
            log::info!("running in the background for the command line");
            remote().started_in_background();
            return;
        }
        self.restore();
        self.run(command);
        if self.count() == 0 {
            self.open_window(Opening::empty());
        }
    }

    /// Open the windows the session remembers.
    fn restore(self) {
        for window in self.session.with(|session| session.windows.clone()) {
            let tabs = TabsOpening {
                queries: window.tabs,
                active: window.active_tab,
            };
            let opening = match window.workspace {
                Some(file) => Opening::Saved(file),
                None => Opening::Untitled {
                    repos: window
                        .repos
                        .iter()
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect(),
                    scope: window.scope,
                },
            };
            self.open_window_with_tabs(opening, tabs);
        }
    }

    /// Carry out a command a later launch forwarded. Launching without
    /// arguments opens a new window, as `code` does, or brings back the last
    /// session when the app was running without windows.
    pub fn forwarded(self, command: Command) {
        log::info!("a later launch asked for {command:?}");
        match command {
            Command::Start if self.count() == 0 => {
                self.restore();
                if self.count() == 0 {
                    self.open_window(Opening::empty());
                }
            }
            Command::Start => {
                self.open_window(Opening::empty());
            }
            command => self.run(command),
        }
    }

    /// Carry out a command-line request in the running app.
    fn run(self, command: Command) {
        match command {
            Command::Background => {}
            Command::Start | Command::Help => {
                if let Some(target) = self.last() {
                    target.focus();
                }
            }
            Command::Open {
                folders,
                workspaces,
            } => {
                if !folders.is_empty() {
                    self.open_window(Opening::Untitled {
                        repos: hub().register(&folders, true).unwrap_or_default(),
                        scope: Vec::new(),
                    });
                }
                for file in workspaces {
                    self.open_workspace(&file);
                }
            }
            Command::Add(folders) => {
                let target = self
                    .last()
                    .unwrap_or_else(|| self.open_window(Opening::empty()));
                target.add_repositories(folders);
                target.focus();
            }
            Command::Remove(folders) => {
                if let Some(target) = self.last() {
                    target.remove_folders(&folders);
                    target.focus();
                }
            }
        }
    }

    /// Focus the window showing `file`, or open a new one for it.
    fn open_workspace(self, file: &Path) {
        let file = repo::identity(file);
        match self.window_for(&file) {
            Some(window) => window.focus(),
            None => {
                self.open_window(Opening::Saved(file));
            }
        }
    }

    // ----- windows -------------------------------------------------------------

    /// Open a window on `opening`.
    pub fn open_window(self, opening: Opening) -> SearchApp {
        self.open_window_with_tabs(opening, TabsOpening::default())
    }

    /// Open a window on `opening` with the search tabs of `tabs`.
    fn open_window_with_tabs(self, opening: Opening, tabs: TabsOpening) -> SearchApp {
        let id = self.next_id.with(|next| {
            *next += 1;
            *next - 1
        });
        let count = self.count();
        let app = SearchApp::new(id, opening, tabs);
        self.open.with(|open| open.push(app));
        // Once it can be found: what draws the window looks it up.
        frames().open(FrameId::Search(id), count);
        log::info!("opened a window");
        self.save();
        app
    }

    /// The most recently focused window.
    fn last(self) -> Option<SearchApp> {
        self.open.with(|open| open.last().copied())
    }

    /// The open window `id`.
    pub fn app(self, id: usize) -> Option<SearchApp> {
        self.open
            .with(|open| open.iter().copied().find(|window| window.id == id))
    }

    /// Tell every open window something.
    pub fn each(self, f: impl Fn(SearchApp)) {
        self.open.get().into_iter().for_each(f);
    }

    /// The window showing the saved workspace `file`.
    pub fn window_for(self, file: &Path) -> Option<SearchApp> {
        let mut windows = self.open.get().into_iter();
        windows.find(|window| window.workspace.get().as_deref() == Some(file))
    }

    /// How many windows are open.
    pub fn count(self) -> usize {
        self.open.with(|open| open.len())
    }

    /// Note that the window `id` was focused, so it is the target of `--add`.
    pub fn activated(self, id: usize) {
        let moved = self.open.with(|open| {
            let index = open.iter().position(|window| window.id == id);
            match index {
                Some(index) if index + 1 < open.len() => {
                    let window = open.remove(index);
                    open.push(window);
                    true
                }
                _ => false,
            }
        });
        if moved {
            self.save();
        }
    }

    /// The window `id` closed. When it was the last search window, the
    /// developer tools close with it and the app quits, unless the command
    /// line is using it; the session keeps the window, to open it again next
    /// time.
    pub fn closed(self, id: usize) {
        let closed = self.open.with(|open| {
            let index = open.iter().position(|window| window.id == id)?;
            Some(open.remove(index))
        });
        let Some(window) = closed else {
            return;
        };
        frames().close(FrameId::Search(id));
        window.closed();
        let left = self.count();
        log::info!("closed a window; {left} search windows left");
        if left > 0 {
            self.save();
            return;
        }
        devtools().close();
        self.quit_if_unused();
    }

    /// With no windows open, quit unless tasks or the command line use the app.
    pub fn quit_if_unused(self) {
        if self.count() > 0 || devtools().is_open() {
            return;
        }
        if tasks().keeps_app_running() {
            log::info!("staying in the background until the tasks finish");
        } else if remote().keeps_app_running() {
            log::info!("staying in the background for the command line");
        } else {
            crate::system::quit();
        }
    }

    /// Problems found while starting, once.
    pub fn take_startup_errors(self) -> Vec<String> {
        self.startup_errors.replace(Vec::new())
    }

    // ----- the session ---------------------------------------------------------

    pub fn config(self) -> ConfigDir {
        self.config.get()
    }

    pub fn recent(self) -> Vec<PathBuf> {
        self.session.with(|session| session.recent.clone())
    }

    /// What the last clone from GitHub used.
    pub fn clone_defaults(self) -> CloneDefaults {
        self.session.with(|session| session.clone.clone())
    }

    pub fn set_clone_defaults(self, defaults: CloneDefaults) {
        self.change_session(|session| session.clone = defaults);
    }

    /// The scope last used with the saved workspace `file`.
    pub fn saved_scope(self, file: &Path) -> Vec<String> {
        self.session
            .with(|session| session.scopes.get(file).cloned())
            .unwrap_or_default()
    }

    /// Put `file` at the top of the recent list.
    pub fn remember(self, file: &Path) {
        self.change_session(|session| session.remember(file));
    }

    /// Take `file` off the recent list, as asked; the file and its saved
    /// scope stay.
    pub fn forget_recent(self, file: &Path) {
        self.change_session(|session| session.recent.retain(|recent| recent != file));
    }

    /// Drop a workspace file that can no longer be opened.
    pub fn forget(self, file: &Path) {
        self.change_session(|session| session.forget(file));
    }

    fn change_session(self, f: impl FnOnce(&mut Session)) {
        self.session.update(f);
        self.save();
    }

    /// Write down the open windows, once the change that asks for it is done.
    pub fn save(self) {
        self.saves.update(|count| *count += 1);
    }

    pub fn save_now(self) {
        let windows: Vec<WindowSession> = self
            .open
            .get()
            .into_iter()
            .map(SearchApp::session_state)
            .collect();
        if windows.is_empty() {
            // The last window closed: keep the session that still lists it.
            return;
        }
        let mut session = self.session.get();
        for window in &windows {
            if let Some(file) = &window.workspace {
                session.scopes.insert(file.clone(), window.scope.clone());
            }
        }
        session.windows = windows;
        self.session.set(session.clone());
        if self.session_locked {
            return;
        }
        // Failing to remember windows is not worth interrupting anyone for.
        if let Err(error) = session.save(&self.config.with(|config| config.session_file())) {
            log::warn!("could not save the session: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests;
