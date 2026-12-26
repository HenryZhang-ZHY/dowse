//! The app's windows: opening them on a workspace, restoring them from the
//! last session, carrying out command-line requests, and remembering them
//! for next time.

use std::path::{Path, PathBuf};

use nsh_core::element::desktop::WindowRef;

use crate::entity::*;

use crate::state::app::{SearchApp, TabsOpening};
use crate::state::devtools;
use crate::state::hub::RepoHub;
use crate::state::remote::Remote;
use crate::state::tasks::TaskHub;
use dowse::engine::config::ConfigDir;
use dowse::engine::repo;
use dowse::engine::session::{CloneDefaults, Session, WindowSession};
use dowse::launch::Command;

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

/// Shows windows. The views provide it, so the state can open windows without
/// knowing what is in them.
#[derive(Clone, Copy)]
pub struct Host {
    /// Open a window on the app, given how many are open already.
    pub search: fn(&Entity<SearchApp>, usize) -> Option<WindowRef>,
    pub devtools: fn(&Entity<devtools::DevTools>) -> Option<WindowRef>,
}

/// An open window.
#[derive(Clone)]
pub struct OpenWindow {
    pub id: usize,
    pub app: Entity<SearchApp>,
    window: WindowRef,
    /// The saved workspace it shows. Kept here because a window asking which
    /// window shows a file may be the one being updated, which nobody can
    /// read meanwhile.
    workspace: Option<PathBuf>,
}

impl OpenWindow {
    pub fn focus(&self) {
        self.window.focus();
    }
}

pub struct Windows {
    host: Host,
    next_id: usize,
    config: ConfigDir,
    /// Recent workspaces and their scopes. Its windows are rebuilt from the
    /// open windows on every save.
    session: Session,
    /// Set when the session could not be read, so it is never overwritten.
    session_locked: bool,
    /// A save is scheduled.
    save_pending: bool,
    /// Problems found while starting, for the first window to show.
    startup_errors: Vec<String>,
    /// Open windows, the most recently focused last.
    open: Vec<OpenWindow>,
}

impl Windows {
    /// Read the settings and create the shared repository hub.
    pub fn init(root: PathBuf, host: Host, cx: &mut App) {
        let config = ConfigDir::new(root);
        let mut startup_errors = Vec::new();
        let (session, session_locked) = match Session::load(&config.session_file()) {
            Ok(session) => (session, false),
            Err(error) => {
                startup_errors.push(format!(
                    "{error:#}. Open windows will not be remembered until it is fixed."
                ));
                (Session::default(), true)
            }
        };
        startup_errors.extend(RepoHub::init(&config, cx));
        cx.set_global(Self {
            host,
            next_id: 0,
            config,
            session,
            session_locked,
            save_pending: false,
            startup_errors,
            open: Vec::new(),
        });
    }

    // ----- starting ------------------------------------------------------------

    /// Bring back the last session's windows, then carry out `command`. In
    /// the background, for the command line, open none.
    pub fn start(command: Command, cx: &mut App) {
        if command == Command::Background {
            log::info!("running in the background for the command line");
            Remote::started_in_background(cx);
            return;
        }
        Self::restore(cx);
        Self::run(command, cx);
        if Self::count(cx) == 0 {
            Self::open_window(Opening::empty(), cx);
        }
    }

    /// Open the windows the session remembers.
    fn restore(cx: &mut App) {
        let restored: Vec<WindowSession> =
            cx.global(|windows: &Self| windows.session.windows.clone());
        for window in restored {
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
            Self::open_window_with_tabs(opening, tabs, cx);
        }
    }

    /// Carry out a command a later launch forwarded. Launching without
    /// arguments opens a new window, as `code` does, or brings back the last
    /// session when the app was running without windows.
    pub fn forwarded(command: Command, cx: &mut App) {
        log::info!("a later launch asked for {command:?}");
        match command {
            Command::Start if Self::count(cx) == 0 => {
                Self::restore(cx);
                if Self::count(cx) == 0 {
                    Self::new_window(cx);
                }
            }
            Command::Start => Self::new_window(cx),
            command => Self::run(command, cx),
        }
    }

    /// Carry out a command-line request in the running app.
    pub fn run(command: Command, cx: &mut App) {
        match command {
            Command::Background => {}
            Command::Start | Command::Help => {
                if let Some(target) = Self::last(cx) {
                    target.focus();
                }
            }
            Command::Open {
                folders,
                workspaces,
            } => {
                if !folders.is_empty() {
                    let hub = RepoHub::global(cx);
                    let repos = hub
                        .update(cx, |hub, _| hub.register(&folders, true))
                        .unwrap_or_default();
                    Self::open_window(
                        Opening::Untitled {
                            repos,
                            scope: Vec::new(),
                        },
                        cx,
                    );
                }
                for file in workspaces {
                    Self::open_workspace(&file, cx);
                }
            }
            Command::Add(folders) => {
                let target = match Self::last(cx) {
                    Some(target) => target,
                    None => match Self::open_window(Opening::empty(), cx) {
                        Some(target) => target,
                        None => return,
                    },
                };
                target
                    .app
                    .update(cx, |app, cx| app.add_repositories(folders, cx));
                target.focus();
            }
            Command::Remove(folders) => {
                if let Some(target) = Self::last(cx) {
                    target
                        .app
                        .update(cx, |app, cx| app.remove_folders(&folders, cx));
                    target.focus();
                }
            }
        }
    }

    /// Focus the window showing `file`, or open a new one for it.
    pub fn open_workspace(file: &Path, cx: &mut App) {
        let file = repo::identity(file);
        match Self::window_for(&file, cx) {
            Some(window) => window.focus(),
            None => {
                Self::open_window(Opening::Saved(file), cx);
            }
        }
    }

    // ----- windows -------------------------------------------------------------

    /// Open a window on `opening`.
    fn open_window(opening: Opening, cx: &mut App) -> Option<OpenWindow> {
        Self::open_window_with_tabs(opening, TabsOpening::default(), cx)
    }

    /// Open a window on `opening` with the search tabs of `tabs`.
    fn open_window_with_tabs(
        opening: Opening,
        tabs: TabsOpening,
        cx: &mut App,
    ) -> Option<OpenWindow> {
        let (host, id, count) = cx.global_mut(|windows: &mut Self| {
            windows.next_id += 1;
            (windows.host, windows.next_id, windows.open.len())
        });
        let app = cx.new(|cx| SearchApp::new(id, opening, tabs, cx));
        let Some(window) = (host.search)(&app, count) else {
            app.update(cx, |app, cx| app.closed(cx));
            return None;
        };
        log::info!("opened a window");
        let workspace = app.update(cx, |app, _| {
            app.window = Some(window.clone());
            app.workspace_file().map(Path::to_path_buf)
        });
        let open = OpenWindow {
            id,
            app,
            window,
            workspace,
        };
        cx.global_mut(|windows: &mut Self| windows.open.push(open.clone()));
        Self::save(cx);
        Some(open)
    }

    /// Open a new window with an empty untitled workspace.
    pub fn new_window(cx: &mut App) {
        Self::open_window(Opening::empty(), cx);
    }

    /// The most recently focused window.
    fn last(cx: &App) -> Option<OpenWindow> {
        cx.global(|windows: &Self| windows.open.last().cloned())
    }

    /// The window showing the saved workspace `file`.
    pub fn window_for(file: &Path, cx: &App) -> Option<OpenWindow> {
        cx.global(|windows: &Self| {
            windows
                .open
                .iter()
                .find(|window| window.workspace.as_deref() == Some(file))
                .cloned()
        })
    }

    /// How many windows are open.
    pub fn count(cx: &App) -> usize {
        cx.global(|windows: &Self| windows.open.len())
    }

    /// The window `id` now shows `workspace`.
    pub fn set_workspace(id: usize, workspace: Option<PathBuf>, cx: &mut App) {
        cx.global_mut(|windows: &mut Self| {
            if let Some(window) = windows.open.iter_mut().find(|window| window.id == id) {
                window.workspace = workspace;
            }
        });
        Self::save(cx);
    }

    /// Note that the window `id` was focused, so it is the target of `--add`.
    pub fn activated(id: usize, cx: &mut App) {
        let moved = cx.global_mut(|windows: &mut Self| {
            let index = windows.open.iter().position(|window| window.id == id);
            match index {
                Some(index) if index + 1 < windows.open.len() => {
                    let window = windows.open.remove(index);
                    windows.open.push(window);
                    true
                }
                _ => false,
            }
        });
        if moved {
            Self::save(cx);
        }
    }

    /// The window `id` closed. When it was the last search window, the
    /// developer tools close with it and the app quits, unless the command
    /// line is using it; the session keeps the window, to open it again next
    /// time.
    pub fn closed(id: usize, cx: &mut App) {
        let closed = cx.global_mut(|windows: &mut Self| {
            let index = windows.open.iter().position(|window| window.id == id)?;
            Some((windows.open.remove(index), windows.open.len()))
        });
        let Some((window, left)) = closed else {
            return;
        };
        window.app.update(cx, |app, cx| app.closed(cx));
        log::info!("closed a window; {left} search windows left");
        if left > 0 {
            Self::save(cx);
            return;
        }
        devtools::close(cx);
        Self::quit_if_unused(cx);
    }

    /// With no windows open, quit unless tasks or the command line use the app.
    pub fn quit_if_unused(cx: &mut App) {
        if Self::count(cx) > 0 || devtools::is_open(cx) {
            return;
        }
        if TaskHub::keeps_app_running(cx) {
            log::info!("staying in the background until the tasks finish");
        } else if Remote::keeps_app_running(cx) {
            log::info!("staying in the background for the command line");
        } else {
            crate::system::quit();
        }
    }

    /// Problems found while starting, once.
    pub fn take_startup_errors(cx: &mut App) -> Vec<String> {
        cx.global_mut(|windows: &mut Self| std::mem::take(&mut windows.startup_errors))
    }

    // ----- the session ---------------------------------------------------------

    pub fn host(cx: &App) -> Host {
        cx.global(|windows: &Self| windows.host)
    }

    pub fn config(cx: &App) -> ConfigDir {
        cx.global(|windows: &Self| windows.config.clone())
    }

    pub fn workspaces_dir(cx: &App) -> PathBuf {
        cx.global(|windows: &Self| windows.config.workspaces_dir())
    }

    pub fn recent(cx: &App) -> Vec<PathBuf> {
        cx.global(|windows: &Self| windows.session.recent.clone())
    }

    /// What the last clone from GitHub used.
    pub fn clone_defaults(cx: &App) -> CloneDefaults {
        cx.global(|windows: &Self| windows.session.clone.clone())
    }

    pub fn set_clone_defaults(defaults: CloneDefaults, cx: &mut App) {
        let changed = cx.global_mut(|windows: &mut Self| {
            let changed = windows.session.clone != defaults;
            windows.session.clone = defaults;
            changed
        });
        if changed {
            Self::save(cx);
        }
    }

    /// The scope last used with the saved workspace `file`.
    pub fn saved_scope(file: &Path, cx: &App) -> Vec<String> {
        cx.global(|windows: &Self| windows.session.scopes.get(file).cloned())
            .unwrap_or_default()
    }

    /// Put `file` at the top of the recent list.
    pub fn remember(file: &Path, cx: &mut App) {
        cx.global_mut(|windows: &mut Self| windows.session.remember(file));
        Self::save(cx);
    }

    /// Take `file` off the recent list, as asked; the file and its saved
    /// scope stay.
    pub fn forget_recent(file: &Path, cx: &mut App) {
        cx.global_mut(|windows: &mut Self| windows.session.recent.retain(|recent| recent != file));
        Self::save(cx);
    }

    /// Drop a workspace file that can no longer be opened.
    pub fn forget(file: &Path, cx: &mut App) {
        cx.global_mut(|windows: &mut Self| windows.session.forget(file));
        Self::save(cx);
    }

    /// Write down the open windows, once the current update is over: windows
    /// call this while they change, when they cannot be read.
    pub fn save(cx: &mut App) {
        let pending =
            cx.global_mut(|windows: &mut Self| std::mem::replace(&mut windows.save_pending, true));
        if !pending {
            cx.defer(Self::save_now);
        }
    }

    pub fn save_now(cx: &mut App) {
        let open: Vec<Entity<SearchApp>> = cx.global(|windows: &Self| {
            windows
                .open
                .iter()
                .map(|window| window.app.clone())
                .collect()
        });
        let states: Vec<WindowSession> = open
            .iter()
            .map(|app| app.read(cx).session_state())
            .collect();
        cx.global_mut(|windows: &mut Self| windows.write_session(states));
    }

    fn write_session(&mut self, states: Vec<WindowSession>) {
        self.save_pending = false;
        if states.is_empty() {
            // The last window closed: keep the session that still lists it.
            return;
        }
        for state in &states {
            if let Some(file) = &state.workspace {
                self.session
                    .scopes
                    .insert(file.clone(), state.scope.clone());
            }
        }
        self.session.windows = states;
        if self.session_locked {
            return;
        }
        // Failing to remember windows is not worth interrupting anyone for.
        if let Err(error) = self.session.save(&self.config.session_file()) {
            log::warn!("could not save the session: {error:#}");
        }
    }
}
