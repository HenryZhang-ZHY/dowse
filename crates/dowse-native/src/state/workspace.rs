//! A window's workspace: untitled or saved to a `.dowse-workspace` file,
//! switching to another one, saving it, and asking before an untitled one
//! with repositories is thrown away.

use std::path::{Path, PathBuf};

use crate::state::app::SearchApp;
use crate::state::windows::Opening;
use crate::state::work::act;
use crate::state::{hub, windows};
use crate::system;
use dowse_core::engine::repo::{self, Scope};
use dowse_core::engine::session::WindowSession;
use dowse_core::engine::workspace;

impl SearchApp {
    /// Close this window without asking.
    pub fn close_window(self) {
        windows().closed(self.id);
    }

    pub fn workspace_name(self) -> String {
        self.workspace.with(|file| match file {
            Some(file) => workspace::name(file),
            None => "Untitled Workspace".into(),
        })
    }

    /// The folders of the window's repositories.
    fn member_paths(self) -> Vec<PathBuf> {
        self.members
            .with(|members| members.iter().map(PathBuf::from).collect())
    }

    /// What the session remembers about this window.
    pub fn session_state(self) -> WindowSession {
        let workspace = self.workspace.get();
        WindowSession {
            repos: match workspace {
                Some(_) => Vec::new(),
                None => self.member_paths(),
            },
            workspace,
            scope: self
                .scope
                .with(|scope| scope.tags().map(str::to_string).collect()),
            tabs: self.tab_queries(),
            active_tab: self.active_tab.get(),
        }
    }

    /// An untitled workspace that would be lost if the window closed.
    fn has_unsaved_repositories(self) -> bool {
        self.workspace.with(Option::is_none) && self.members.with(|members| !members.is_empty())
    }

    // ----- switching -----------------------------------------------------------

    /// Show `opening` in this window, replacing the current workspace.
    pub fn show_workspace(self, opening: Opening) {
        if let Err(error) = self.apply_workspace(opening) {
            self.notify_error(error);
        }
    }

    /// Switch to `opening`. Returns why a saved workspace could not be
    /// opened, in which case nothing changes.
    pub fn apply_workspace(self, opening: Opening) -> Result<(), String> {
        let (file, repos, scope) = match opening {
            Opening::Untitled { repos, scope } => (None, repos, scope),
            Opening::Saved(file) => {
                let file = repo::identity(&file);
                match read_workspace(&file) {
                    Ok(repos) => {
                        windows().remember(&file);
                        let scope = windows().saved_scope(&file);
                        (Some(file), repos, scope)
                    }
                    Err(error) => {
                        windows().forget(&file);
                        return Err(format!("Could not open {}: {error:#}", file.display()));
                    }
                }
            }
        };
        self.workspace.set(file);
        self.scope.set(Scope::new(scope));
        self.set_members(repos);
        self.reset_search();
        self.sync_tag_inputs();
        self.schedule_search(false);
        windows().save();
        Ok(())
    }

    pub fn title(self) -> String {
        format!("{} — dowse", self.workspace_name())
    }

    /// Write the repository list where this workspace keeps it: its file, or
    /// the session for an untitled one.
    pub fn persist_members(self) {
        if let Some(file) = self.workspace.get()
            && let Err(error) = workspace::save(&file, &self.member_paths())
        {
            self.notify_error(format!("Could not save the workspace: {error:#}"));
        }
        windows().save();
    }

    // ----- commands ------------------------------------------------------------

    /// Folders dropped on the window join its workspace; a dropped workspace
    /// file opens.
    pub fn drop_paths(self, paths: &[PathBuf]) {
        let (files, folders): (Vec<PathBuf>, Vec<PathBuf>) = paths
            .iter()
            .cloned()
            .partition(|path| workspace::is_workspace_file(path));
        let folders: Vec<PathBuf> = folders.into_iter().filter(|path| path.is_dir()).collect();
        if !folders.is_empty() {
            self.add_repositories(folders);
        }
        if let Some(file) = files.into_iter().next() {
            self.open_workspace_file(file);
        }
    }

    pub fn prompt_open_workspace(self) {
        self.spawn(async move {
            let picked = system::pick_file("Open", "dowse workspace", workspace::EXTENSION).await;
            if let Some(file) = picked {
                act(|| self.open_workspace_file(file));
            }
        });
    }

    /// Open a saved workspace in this window, or focus the window already
    /// showing it.
    pub fn open_workspace_file(self, file: PathBuf) {
        let file = repo::identity(&file);
        match windows().window_for(&file) {
            Some(window) if window.id == self.id => {}
            Some(window) => window.focus(),
            None => self.replace_workspace(Opening::Saved(file)),
        }
    }

    /// Start a new, empty untitled workspace in this window.
    pub fn new_workspace(self) {
        self.replace_workspace(Opening::empty());
    }

    /// Show `opening` in this window, unless the user would rather keep what
    /// it shows.
    fn replace_workspace(self, opening: Opening) {
        self.spawn(async move {
            if self.confirm_discard().await {
                act(|| self.show_workspace(opening));
            }
        });
    }

    /// Ask for a file and save the workspace there. Returns whether it was
    /// saved.
    pub async fn save_workspace_as(self) -> bool {
        let (directory, name) = match act(|| self.workspace.get()) {
            Some(file) => (
                file.parent().map(Path::to_path_buf).unwrap_or_default(),
                workspace::name(&file),
            ),
            None => {
                let directory = windows().config().workspaces_dir();
                std::fs::create_dir_all(&directory).ok();
                (directory, "Workspace".into())
            }
        };
        let suggested = format!("{name}.{}", workspace::EXTENSION);
        match system::pick_new_file(&directory, &suggested).await {
            Some(file) => act(|| self.save_workspace_to(file)),
            None => false,
        }
    }

    fn save_workspace_to(self, file: PathBuf) -> bool {
        let file = if workspace::is_workspace_file(&file) {
            file
        } else {
            let mut named = file.into_os_string();
            named.push(format!(".{}", workspace::EXTENSION));
            PathBuf::from(named)
        };
        if let Err(error) = workspace::save(&file, &self.member_paths()) {
            self.notify_error(format!("Could not save the workspace: {error:#}"));
            return false;
        }
        let file = repo::identity(&file);
        self.notify_info(format!("Saved {}", file.display()));
        windows().remember(&file);
        self.workspace.set(Some(file));
        true
    }

    /// Before an untitled workspace with repositories is replaced, ask whether
    /// to save it. Returns whether to go ahead.
    async fn confirm_discard(self) -> bool {
        if !act(|| self.has_unsaved_repositories()) {
            return true;
        }
        let answer = system::choose(
            "Save the untitled workspace?",
            "Its repositories are forgotten if you don't save it. Their indexes and tags are kept.",
            &[
                ("save", "Save…"),
                ("discard", "Don't Save"),
                ("cancel", "Cancel"),
            ],
        )
        .await;
        match answer.as_deref() {
            Some("save") => self.save_workspace_as().await,
            None => false,
            Some(_) => true,
        }
    }

    /// Whether the window may close now. Closing the last window quits, and
    /// the session keeps every workspace, so only a window closing while
    /// others stay open asks about an unsaved workspace.
    pub fn should_close(self) -> bool {
        if self.close_confirmed.get() || windows().count() <= 1 || !self.has_unsaved_repositories()
        {
            return true;
        }
        self.spawn(async move {
            if self.confirm_discard().await {
                act(|| {
                    self.close_confirmed.replace(true);
                    self.close_window();
                });
            }
        });
        false
    }
}

/// The repositories of the workspace in `file`, known to the library.
fn read_workspace(file: &Path) -> anyhow::Result<Vec<String>> {
    hub().register(&workspace::load(file)?, false)
}
