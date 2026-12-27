//! The repositories page's state and behaviour: its sections, filtering and
//! selecting the workspace's repositories to act on several at once, and
//! listing an owner's GitHub repositories to clone. Rendering is in
//! `repos_page.rs`; the clones and pulls themselves run in [`TaskHub`].

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nsh_core::prelude::PropEnum;

use crate::entity::*;

use crate::state::app::{Page, SearchApp};
use crate::state::field::TextField;
use crate::state::hub::{IndexJob, RepoView};
use crate::state::tasks::{CloneJob, TaskHub};
use crate::state::windows::Windows;
use dowse_core::app::format;
use dowse_core::engine::github::{self, CloneMode, ListProgress, RemoteFilter, RemoteRepo};
use dowse_core::engine::repo;
use dowse_core::engine::session::CloneDefaults;
use dowse_core::engine::settings::{IndexLocation, IndexSettings};
use dowse_core::engine::sync::Interval;
use dowse_core::engine::tasks::{TaskKind, TaskState};

/// A part of the repositories page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum Section {
    #[default]
    Workspace,
    GitHub,
    Tasks,
    Settings,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Workspace,
        Section::GitHub,
        Section::Tasks,
        Section::Settings,
    ];
}

/// The repositories page of one window.
pub struct Manager {
    pub section: Section,
    /// Filters the workspace's repositories.
    pub filter: TextField,
    /// Workspace repositories selected for a bulk action, by id.
    pub selected: BTreeSet<String>,
    /// The repository whose details are shown.
    pub expanded: Option<String>,
    /// Tags to add to (or, with `-`, remove from) the selected repositories.
    pub bulk_tags: TextField,
    /// Whether each repository is a git repository, by id: asked of the
    /// disk once, not on every frame.
    git: RefCell<HashMap<String, bool>>,
    /// Explorer's menu for dowse, read from the registry once.
    #[cfg(windows)]
    explorer: RefCell<Option<(PathBuf, dowse_core::app::shell::State)>>,
    pub github: GithubPanel,
}

/// Listing an owner's repositories on GitHub and choosing some to clone.
pub struct GithubPanel {
    pub owner: TextField,
    pub filter: TextField,
    pub destination: TextField,
    pub tags: TextField,
    pub mode: CloneMode,
    pub pull_every: Option<Interval>,
    pub forks: bool,
    pub archived: bool,
    pub listing: Listing,
    /// Chosen repositories, by `owner/name`.
    pub selected: BTreeSet<String>,
    /// Indexes into the listing that the filter keeps.
    pub visible: Vec<usize>,
    /// The signed-in user, once known.
    pub me: Option<String>,
    load_task: Option<Task<()>>,
    /// Stops the listing running.
    cancel: Option<Arc<AtomicBool>>,
}

/// An owner's repositories on GitHub, as far as they are listed.
#[derive(Default)]
pub struct Listing {
    pub state: ListingState,
    /// Whose they are: as typed until GitHub says.
    pub owner: String,
    /// Most recently pushed first.
    pub repos: Vec<RemoteRepo>,
    pub progress: ListProgress,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ListingState {
    #[default]
    NotLoaded,
    Loading,
    Loaded,
    /// Stopped before the end; `repos` holds what came before.
    Stopped,
    Failed(String),
}

impl Listing {
    pub fn repos(&self) -> &[RemoteRepo] {
        &self.repos
    }

    pub fn is_loading(&self) -> bool {
        self.state == ListingState::Loading
    }
}

/// What a listing running in the background says.
enum ListingEvent {
    Me(String),
    Page(Vec<RemoteRepo>, ListProgress),
    /// The error, when it failed.
    Done(Option<String>),
}

impl GithubPanel {
    /// Stop the listing running, if one is.
    pub fn stop_listing(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.load_task = None;
    }
}

impl Drop for GithubPanel {
    fn drop(&mut self) {
        self.stop_listing();
    }
}

/// Where a GitHub repository stands on this machine.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoteStatus {
    Available,
    /// Its folder under the destination is a git repository already.
    Cloned,
    Queued,
    Cloning(Option<f32>),
    Failed(String),
}

impl Manager {
    pub fn new(cx: &App) -> Self {
        let defaults = Windows::clone_defaults(cx);
        Self {
            section: Section::Workspace,
            filter: TextField::new(""),
            selected: BTreeSet::new(),
            expanded: None,
            bulk_tags: TextField::new(""),
            git: RefCell::default(),
            #[cfg(windows)]
            explorer: RefCell::default(),
            github: GithubPanel {
                owner: TextField::new(defaults.owner.clone().unwrap_or_default()),
                filter: TextField::new(""),
                destination: TextField::new(
                    defaults
                        .root
                        .as_ref()
                        .map(|root| root.display().to_string())
                        .unwrap_or_default(),
                ),
                tags: TextField::new(""),
                mode: defaults.mode,
                pull_every: None,
                forks: false,
                archived: false,
                listing: Listing::default(),
                selected: BTreeSet::new(),
                visible: Vec::new(),
                me: None,
                load_task: None,
                cancel: None,
            },
        }
    }
}

impl Manager {
    /// Whether the repository `id` is a git repository.
    pub fn is_git(&self, id: &str) -> bool {
        *self
            .git
            .borrow_mut()
            .entry(id.to_string())
            .or_insert_with(|| std::path::Path::new(id).join(".git").exists())
    }

    /// This program, and whether Explorer's menu starts it.
    #[cfg(windows)]
    pub fn explorer_state(&self) -> Option<(PathBuf, dowse_core::app::shell::State)> {
        let mut cached = self.explorer.borrow_mut();
        if cached.is_none() {
            let exe = std::env::current_exe().ok()?;
            let state = dowse_core::app::shell::state(&exe);
            *cached = Some((exe, state));
        }
        cached.clone()
    }

    #[cfg(windows)]
    pub fn forget_explorer_state(&self) {
        self.explorer.borrow_mut().take();
    }

    /// Look at the disk and registry again, as when the page is shown.
    pub fn forget_disk_state(&self) {
        self.git.borrow_mut().clear();
        #[cfg(windows)]
        self.forget_explorer_state();
    }
}

impl SearchApp {
    pub fn show_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.manager.section = section;
        self.manager.forget_disk_state();
        if section == Section::GitHub
            && self.manager.github.listing.state == ListingState::NotLoaded
        {
            self.start_loading_github(cx);
        }
        cx.notify();
    }

    /// Show the repositories page at `section`.
    pub fn open_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.show_page(Page::Repositories, cx);
        self.show_section(section, cx);
    }

    // ----- the workspace's repositories ---------------------------------------------

    /// Pull the repositories the scope includes.
    pub fn pull_scope(&mut self, cx: &mut Context<Self>) {
        let repos = self.repo_views(cx);
        let ids: Vec<String> = self
            .in_scope(&repos)
            .map(|repo| repo.info.id.clone())
            .collect();
        self.pull_repos(ids, cx);
    }

    /// The workspace's repositories the filter keeps, sorted by name.
    pub fn managed_repos(&self, cx: &App) -> Vec<RepoView> {
        let text = self.manager.filter.value().to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        self.repo_views(cx)
            .into_iter()
            .filter(|view| {
                let haystack = format!(
                    "{} {} {}",
                    view.info.name,
                    view.info.id,
                    view.info.effective_tags().join(" ")
                )
                .to_lowercase();
                words.iter().all(|word| haystack.contains(word))
            })
            .collect()
    }

    /// The selected repositories still in the workspace.
    pub fn selected_ids(&self) -> Vec<String> {
        self.manager
            .selected
            .iter()
            .filter(|id| self.members.contains(id))
            .cloned()
            .collect()
    }

    /// The repositories the filter keeps.
    pub fn shown_ids(&self, cx: &App) -> Vec<String> {
        let shown = self.managed_repos(cx).into_iter();
        shown.map(|repo| repo.info.id.clone()).collect()
    }

    pub fn toggle_selected(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.manager.selected.remove(id) {
            self.manager.selected.insert(id.to_string());
        }
        cx.notify();
    }

    /// Select every repository the filter keeps, or none.
    pub fn select_all_shown(&mut self, select: bool, cx: &mut Context<Self>) {
        if select {
            let ids = self.shown_ids(cx);
            self.manager.selected.extend(ids);
        } else {
            self.manager.selected.clear();
        }
        cx.notify();
    }

    pub fn toggle_expanded_repo(&mut self, id: &str, cx: &mut Context<Self>) {
        self.manager.expanded = match &self.manager.expanded {
            Some(open) if open == id => None,
            _ => Some(id.to_string()),
        };
        cx.notify();
    }

    pub fn pull_repos(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let pullable: Vec<String> = ids
            .into_iter()
            .filter(|id| std::path::Path::new(id).join(".git").exists())
            .collect();
        if pullable.is_empty() {
            self.notify_info("Only git repositories can be pulled.", cx);
            return;
        }
        let count = pullable.len();
        TaskHub::global(cx).update(cx, |tasks, cx| tasks.pull(&pullable, cx));
        if count > 1 {
            self.notify_info(
                format!(
                    "Pulling {}",
                    format::plural(count, "repository", "repositories")
                ),
                cx,
            );
        }
    }

    pub fn index_repos(&mut self, ids: &[String], job: IndexJob, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| {
            for id in ids {
                hub.queue_index(id, job, cx);
            }
        });
    }

    pub fn set_pull_every(
        &mut self,
        ids: &[String],
        every: Option<Interval>,
        cx: &mut Context<Self>,
    ) {
        let result = self.hub.update(cx, |hub, cx| {
            ids.iter()
                .try_for_each(|id| hub.set_pull_every(id, every, cx))
        });
        if let Err(error) = result {
            self.notify_error(format!("Could not save repositories: {error:#}"), cx);
        }
    }

    /// Keep the repositories' indexes at `location`, or where the app's
    /// setting says with `None`; those that change place move.
    pub fn set_index_location(
        &mut self,
        ids: &[String],
        location: Option<IndexLocation>,
        cx: &mut Context<Self>,
    ) {
        let result = self
            .hub
            .update(cx, |hub, cx| hub.set_index_location(ids, location, cx));
        if let Err(error) = result {
            self.notify_error(format!("Could not save repositories: {error:#}"), cx);
        }
    }

    /// Change where indexes are kept; those that change place move.
    pub fn set_index_settings(&mut self, settings: IndexSettings, cx: &mut Context<Self>) {
        let result = self
            .hub
            .update(cx, |hub, cx| hub.set_index_settings(settings, cx));
        if let Err(error) = result {
            self.notify_error(format!("Could not save the settings: {error:#}"), cx);
        }
    }

    /// Pick the folder external indexes go under.
    /// Offer dowse in Explorer's menus, or take it out when it is there.
    pub fn change_explorer_menu(&mut self, cx: &mut Context<Self>) {
        #[cfg(windows)]
        if let Some((exe, state)) = self.manager.explorer_state() {
            use dowse_core::app::shell::{self, State};
            let changed = match state {
                State::Installed => shell::uninstall(),
                State::Missing | State::Elsewhere => shell::install(&exe),
            };
            self.manager.forget_explorer_state();
            if let Err(error) = changed {
                self.notify_error(format!("Could not change Explorer's menu: {error}"), cx);
            }
        }
        cx.notify();
    }

    pub fn browse_external_index_dir(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(path) = crate::system::pick_folder("Keep Indexes Here").await else {
                return;
            };
            this.update(cx, |this, cx| {
                let mut settings = this.hub.read(cx).index_settings().clone();
                settings.external_dir = Some(path);
                this.set_index_settings(settings, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Add the tags in `text` to the selected repositories; `-tag` removes one.
    fn tag_selected(&mut self, text: &str, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        let (removed, added): (Vec<String>, Vec<String>) = repo::parse_tags(text)
            .into_iter()
            .partition(|tag| tag.starts_with('-'));
        let removed: Vec<String> = removed
            .iter()
            .map(|tag| tag.trim_start_matches('-').to_string())
            .filter(|tag| !tag.is_empty())
            .collect();
        if ids.is_empty() || (added.is_empty() && removed.is_empty()) {
            return;
        }
        let result = self.hub.update(cx, |hub, cx| {
            ids.iter().try_for_each(|id| {
                let mut tags = hub.library_tags(id);
                tags.retain(|tag| !removed.contains(tag));
                for tag in &added {
                    if !tags.contains(tag) {
                        tags.push(tag.clone());
                    }
                }
                hub.set_tags(id, tags, cx)
            })
        });
        match result {
            Ok(()) => {
                self.manager.bulk_tags.set("");
                self.notify_info(
                    format!(
                        "Tagged {}",
                        format::plural(ids.len(), "repository", "repositories")
                    ),
                    cx,
                );
            }
            Err(error) => self.notify_error(format!("Could not save repositories: {error:#}"), cx),
        }
    }

    pub fn apply_bulk_tags(&mut self, cx: &mut Context<Self>) {
        let text = self.manager.bulk_tags.value();
        self.tag_selected(&text, cx);
    }

    pub fn remove_selected(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        let count = ids.len();
        for id in &ids {
            self.manager.selected.remove(id);
        }
        self.remove_ids(&ids, cx);
        self.notify_info(
            format!(
                "Removed {} from this workspace",
                format::plural(count, "repository", "repositories")
            ),
            cx,
        );
    }

    // ----- GitHub ---------------------------------------------------------------------

    pub fn load_github(&mut self, cx: &mut Context<Self>) {
        self.start_loading_github(cx);
    }

    fn start_loading_github(&mut self, cx: &mut Context<Self>) {
        let owner = self.manager.github.owner.value().trim().to_string();
        let owner = (!owner.is_empty()).then_some(owner);
        let github = &mut self.manager.github;
        github.stop_listing();
        let cancel = Arc::new(AtomicBool::new(false));
        github.cancel = Some(cancel.clone());
        github.listing = Listing {
            state: ListingState::Loading,
            owner: owner.clone().unwrap_or_else(|| "your account".into()),
            ..Listing::default()
        };
        github.selected.clear();
        github.visible.clear();
        let need_me = github.me.is_none();
        let mut defaults = Windows::clone_defaults(cx);
        defaults.owner = owner.clone();
        Windows::set_clone_defaults(defaults, cx);

        let (sender, received) = async_channel::unbounded();
        if need_me {
            let sender = sender.clone();
            cx.background_spawn(move || {
                if let Ok(me) = github::current_user() {
                    sender.send_blocking(ListingEvent::Me(me)).ok();
                }
            })
            .detach();
        }
        cx.background_spawn(move || {
            let listed = github::list_each(owner.as_deref(), None, &cancel, |repos, progress| {
                sender
                    .send_blocking(ListingEvent::Page(repos, progress))
                    .ok();
            });
            sender
                .send_blocking(ListingEvent::Done(
                    listed.err().map(|error| format!("{error:#}")),
                ))
                .ok();
        })
        .detach();
        // Dropping this (for another listing, or the window) stops listening;
        // `cancel` stops the listing itself.
        self.manager.github.load_task = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = received.recv().await {
                // Take whatever else has arrived too, and show it at once.
                let mut events = vec![event];
                while let Ok(event) = received.try_recv() {
                    events.push(event);
                }
                let shown = this.update(cx, |this, cx| {
                    for event in events {
                        this.on_listing_event(event);
                    }
                    this.refilter_github(cx);
                });
                if shown.is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn on_listing_event(&mut self, event: ListingEvent) {
        let github = &mut self.manager.github;
        let listing = &mut github.listing;
        match event {
            ListingEvent::Me(me) => github.me = Some(me),
            ListingEvent::Page(repos, progress) => {
                if listing.state != ListingState::Loading {
                    return;
                }
                if let Some(first) = repos.first().filter(|_| listing.repos.is_empty()) {
                    listing.owner = first.owner.clone();
                }
                listing.repos.extend(repos);
                github::sort_by_pushed(&mut listing.repos);
                listing.progress = progress;
            }
            ListingEvent::Done(error) => {
                if listing.state != ListingState::Loading {
                    return;
                }
                if listing.repos.is_empty()
                    && let Some(me) = &github.me
                    && listing.owner == "your account"
                {
                    listing.owner = me.clone();
                }
                listing.state = match error {
                    None => ListingState::Loaded,
                    Some(error) => ListingState::Failed(error),
                };
                github.cancel = None;
            }
        }
    }

    /// Stop listing, keeping the repositories listed so far.
    pub fn stop_github(&mut self, cx: &mut Context<Self>) {
        let github = &mut self.manager.github;
        if github.listing.state == ListingState::Loading {
            github.stop_listing();
            github.listing.state = ListingState::Stopped;
            cx.notify();
        }
    }

    pub fn remote_filter(&self) -> RemoteFilter {
        RemoteFilter {
            text: self.manager.github.filter.value(),
            forks: self.manager.github.forks,
            archived: self.manager.github.archived,
        }
    }

    pub fn refilter_github(&mut self, cx: &mut Context<Self>) {
        let filter = self.remote_filter();
        let github = &mut self.manager.github;
        github.visible = github
            .listing
            .repos()
            .iter()
            .enumerate()
            .filter(|(_, repo)| filter.matches(repo))
            .map(|(index, _)| index)
            .collect();
        cx.notify();
    }

    pub fn set_remote_option(
        &mut self,
        forks: Option<bool>,
        archived: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        if let Some(forks) = forks {
            self.manager.github.forks = forks;
        }
        if let Some(archived) = archived {
            self.manager.github.archived = archived;
        }
        self.refilter_github(cx);
    }

    pub fn toggle_remote(&mut self, full_name: &str, cx: &mut Context<Self>) {
        let selected = &mut self.manager.github.selected;
        if !selected.remove(full_name) {
            selected.insert(full_name.to_string());
        }
        cx.notify();
    }

    /// Select every repository shown that can be cloned, or none.
    pub fn select_all_remote(&mut self, select: bool, cx: &mut Context<Self>) {
        if !select {
            self.manager.github.selected.clear();
            cx.notify();
            return;
        }
        let statuses = self.remote_statuses(cx);
        let root = self.destination_root();
        let github = &self.manager.github;
        let repos = github.listing.repos();
        let names: Vec<String> = github
            .visible
            .iter()
            .map(|index| &repos[*index])
            .filter(|repo| {
                matches!(
                    self.remote_status(repo, &statuses, root.as_ref()),
                    RemoteStatus::Available | RemoteStatus::Failed(_)
                )
            })
            .map(|repo| repo.full_name.clone())
            .collect();
        self.manager.github.selected.extend(names);
        cx.notify();
    }

    /// The folder typed as the clones' destination.
    pub fn destination_root(&self) -> Option<PathBuf> {
        let text = self.manager.github.destination.value().trim().to_string();
        (!text.is_empty()).then(|| PathBuf::from(text))
    }

    pub fn browse_destination(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Some(path) = crate::system::pick_folder("Clone Here").await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.manager
                    .github
                    .destination
                    .set(path.display().to_string());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Clone tasks' states, by `owner/name`: the latest task for each.
    pub fn remote_statuses(&self, cx: &App) -> HashMap<String, RemoteStatus> {
        let mut statuses = HashMap::new();
        for info in TaskHub::global(cx).read(cx).infos() {
            if info.kind != TaskKind::Clone {
                continue;
            }
            let status = match &info.state {
                TaskState::Queued => RemoteStatus::Queued,
                TaskState::Running => RemoteStatus::Cloning(info.fraction),
                TaskState::Done { .. } => RemoteStatus::Cloned,
                TaskState::Failed { error } => RemoteStatus::Failed(error.clone()),
                TaskState::Cancelled => continue,
            };
            statuses.insert(info.key.clone(), status);
        }
        statuses
    }

    /// Where `repo` stands: being cloned, cloned, or neither.
    pub fn remote_status(
        &self,
        repo: &RemoteRepo,
        statuses: &HashMap<String, RemoteStatus>,
        root: Option<&PathBuf>,
    ) -> RemoteStatus {
        if let Some(status) = statuses.get(&repo.full_name)
            && *status != RemoteStatus::Cloned
        {
            return status.clone();
        }
        let present = root.is_some_and(|root| {
            let folder = github::clone_destination(root, &repo.full_name);
            self.manager.is_git(&folder.to_string_lossy())
        });
        if present || statuses.get(&repo.full_name) == Some(&RemoteStatus::Cloned) {
            RemoteStatus::Cloned
        } else {
            RemoteStatus::Available
        }
    }

    /// Queue clones of the chosen repositories. Ones already on disk join the
    /// library and workspace at once.
    pub fn clone_selected(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.destination_root() else {
            self.notify_error("Choose a folder to clone into first.", cx);
            return;
        };
        let github = &self.manager.github;
        let chosen: Vec<RemoteRepo> = github
            .listing
            .repos()
            .iter()
            .filter(|repo| github.selected.contains(&repo.full_name))
            .cloned()
            .collect();
        if chosen.is_empty() {
            return;
        }
        let extra_tags = repo::parse_tags(&github.tags.value());
        let (mode, pull_every) = (github.mode, github.pull_every);
        Windows::set_clone_defaults(
            CloneDefaults {
                root: Some(root.clone()),
                mode,
                owner: Windows::clone_defaults(cx).owner,
            },
            cx,
        );

        let target = Some(cx.weak_entity());
        let mut jobs = Vec::new();
        let mut present = Vec::new();
        for remote in &chosen {
            let destination = github::clone_destination(&root, &remote.full_name);
            let mut tags = vec![format!("owner:{}", remote.owner)];
            tags.extend(extra_tags.iter().cloned());
            if destination.join(".git").exists() {
                present.push((destination, tags));
                continue;
            }
            jobs.push(CloneJob {
                full_name: remote.full_name.clone(),
                destination,
                mode,
                tags,
                pull_every,
                window: target.clone(),
            });
        }
        let mut adopted = Vec::new();
        for (folder, tags) in present {
            let result = self
                .hub
                .update(cx, |hub, cx| hub.adopt(&folder, &tags, pull_every, cx));
            match result {
                Ok(id) => adopted.push(id),
                Err(error) => log::warn!("could not add {}: {error:#}", folder.display()),
            }
        }
        let already = adopted.len();
        if !adopted.is_empty() {
            self.adopt_repositories(adopted, cx);
        }
        let queued = TaskHub::global(cx).update(cx, |tasks, cx| tasks.clone_repos(jobs, cx));
        self.manager.github.selected.clear();
        let mut message = match queued.len() {
            0 => String::new(),
            n => format!(
                "Cloning {}",
                format::plural(n, "repository", "repositories")
            ),
        };
        if already > 0 {
            if !message.is_empty() {
                message.push_str("; ");
            }
            message.push_str(&format!(
                "added {} already on disk",
                format::plural(already, "repository", "repositories")
            ));
        }
        if !message.is_empty() {
            self.notify_info(message, cx);
        }
        cx.notify();
    }
}
