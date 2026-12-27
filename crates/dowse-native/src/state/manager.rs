//! The repositories page's state and behaviour: its sections, filtering and
//! selecting the workspace's repositories to act on several at once, and
//! listing an owner's GitHub repositories to clone. Rendering is in
//! `repos_page.rs`; the clones and pulls themselves run in [`TaskHub`].

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::state::app::{Page, SearchApp};
use crate::state::field::TextField;
use crate::state::hub::{IndexJob, RepoView};
use crate::state::tasks::CloneJob;
use crate::state::work::{Slot, StopOnDrop, act};
use crate::state::{hub, tasks, windows};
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

/// The repositories page of one window.
#[derive(Clone, Copy)]
pub struct Manager {
    pub section: Signal<Section>,
    /// Filters the workspace's repositories.
    pub filter: TextField,
    /// Workspace repositories selected for a bulk action, by id.
    pub selected: Signal<BTreeSet<String>>,
    /// The repository whose details are shown.
    pub expanded: Signal<Option<String>>,
    /// Tags to add to (or, with `-`, remove from) the selected repositories.
    pub bulk_tags: TextField,
    disk: Signal<Rc<DiskState>>,
    pub github: GithubPanel,
}

/// What the disk and the registry said, each asked once.
#[derive(Default)]
struct DiskState {
    /// Whether each repository is a git repository, by id.
    git: RefCell<HashMap<String, bool>>,
    /// Explorer's menu for dowse.
    #[cfg(windows)]
    explorer: std::cell::OnceCell<Option<(PathBuf, dowse_core::app::shell::State)>>,
}

/// Listing an owner's repositories on GitHub and choosing some to clone.
#[derive(Clone, Copy)]
pub struct GithubPanel {
    pub owner: TextField,
    pub filter: TextField,
    pub destination: TextField,
    pub tags: TextField,
    pub mode: Signal<CloneMode>,
    pub pull_every: Signal<Option<Interval>>,
    pub forks: Signal<bool>,
    pub archived: Signal<bool>,
    pub listing: Signal<Rc<Listing>>,
    /// Chosen repositories, by `owner/name`.
    pub selected: Signal<BTreeSet<String>>,
    /// Indexes into the listing that the filter keeps.
    pub visible: Memo<Vec<usize>>,
    /// The signed-in user, once known.
    pub me: Signal<Option<String>>,
    pub loading: Slot,
}

/// An owner's repositories on GitHub, as far as they are listed.
#[derive(Clone, Default)]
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
    fn new(defaults: CloneDefaults) -> Self {
        let filter = TextField::new("");
        let (forks, archived) = (signal(false), signal(false));
        let listing = signal_with(Rc::new(Listing::default()), SignalEquals::Never);
        Self {
            owner: TextField::new(defaults.owner.unwrap_or_default()),
            filter,
            destination: TextField::new(
                defaults
                    .root
                    .map(|root| root.display().to_string())
                    .unwrap_or_default(),
            ),
            tags: TextField::new(""),
            mode: signal(defaults.mode),
            pull_every: signal(None),
            forks,
            archived,
            listing,
            selected: signal(BTreeSet::new()),
            visible: computed(move || {
                let filter = RemoteFilter {
                    text: filter.value(),
                    forks: forks.get(),
                    archived: archived.get(),
                };
                let listing = listing.get();
                (0..listing.repos.len())
                    .filter(|&index| filter.matches(&listing.repos[index]))
                    .collect()
            }),
            me: signal(None),
            loading: Slot::new(),
        }
    }

    fn state(self) -> ListingState {
        self.listing.with(|listing| listing.state.clone())
    }

    fn change_listing(self, f: impl FnOnce(&mut Listing)) {
        self.listing.update(|listing| f(Rc::make_mut(listing)));
    }

    fn take(self, event: ListingEvent) {
        match event {
            ListingEvent::Me(me) => self.me.set(Some(me)),
            ListingEvent::Page(repos, progress) => self.change_listing(|listing| {
                if let Some(first) = repos.first().filter(|_| listing.repos.is_empty()) {
                    listing.owner = first.owner.clone();
                }
                listing.repos.extend(repos);
                github::sort_by_pushed(&mut listing.repos);
                listing.progress = progress;
            }),
            ListingEvent::Done(error) => {
                let me = self.me.get();
                self.change_listing(|listing| {
                    if listing.repos.is_empty()
                        && let Some(me) = me
                        && listing.owner == "your account"
                    {
                        listing.owner = me;
                    }
                    listing.state = match error {
                        None => ListingState::Loaded,
                        Some(error) => ListingState::Failed(error),
                    };
                });
            }
        }
    }
}

/// Where a GitHub repository stands on this machine.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum RemoteStatus {
    #[default]
    Available,
    /// Its folder under the destination is a git repository already.
    Cloned,
    Queued,
    Cloning(Option<f32>),
    Failed(String),
}

impl Manager {
    pub fn new() -> Self {
        Self {
            section: signal(Section::Workspace),
            filter: TextField::new(""),
            selected: signal(BTreeSet::new()),
            expanded: signal(None),
            bulk_tags: TextField::new(""),
            disk: signal_with(Rc::default(), SignalEquals::Never),
            github: GithubPanel::new(windows().clone_defaults()),
        }
    }

    /// Whether the repository `id` is a git repository.
    pub fn is_git(self, id: &str) -> bool {
        *self
            .disk
            .get()
            .git
            .borrow_mut()
            .entry(id.to_string())
            .or_insert_with(|| std::path::Path::new(id).join(".git").exists())
    }

    /// This program, and whether Explorer's menu starts it.
    #[cfg(windows)]
    pub fn explorer_state(self) -> Option<(PathBuf, dowse_core::app::shell::State)> {
        let disk = self.disk.get();
        let state = disk.explorer.get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let state = dowse_core::app::shell::state(&exe);
            Some((exe, state))
        });
        state.clone()
    }

    /// Look at the disk and registry again, as when the page is shown.
    pub fn forget_disk_state(self) {
        self.disk.set(Rc::default());
    }
}

impl SearchApp {
    pub fn show_section(self, section: Section) {
        self.manager.section.set(section);
        self.manager.forget_disk_state();
        if section == Section::GitHub && self.manager.github.state() == ListingState::NotLoaded {
            self.load_github();
        }
    }

    /// Show the repositories page at `section`.
    pub fn open_section(self, section: Section) {
        self.show_page(Page::Repositories);
        self.show_section(section);
    }

    // ----- the workspace's repositories ---------------------------------------------

    /// Pull the repositories the scope includes.
    pub fn pull_scope(self) {
        let repos = self.views_in_scope().into_iter();
        self.pull_repos(repos.map(|repo| repo.info.id.clone()).collect());
    }

    /// The workspace's repositories the filter keeps, sorted by name.
    pub fn managed_repos(self) -> Vec<RepoView> {
        let text = self.manager.filter.value().to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        self.repo_views()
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
    pub fn selected_ids(self) -> Vec<String> {
        let members = self.members.get();
        let selected = self.manager.selected.get().into_iter();
        selected.filter(|id| members.contains(id)).collect()
    }

    /// The repositories the filter keeps.
    pub fn shown_ids(self) -> Vec<String> {
        let shown = self.managed_repos().into_iter();
        shown.map(|repo| repo.info.id.clone()).collect()
    }

    pub fn toggle_selected(self, id: &str) {
        self.manager
            .selected
            .update(|selected| toggle(selected, id));
    }

    /// Select every repository the filter keeps, or none.
    pub fn select_all_shown(self, select: bool) {
        if select {
            let ids = self.shown_ids();
            self.manager
                .selected
                .update(|selected| selected.extend(ids));
        } else {
            self.manager.selected.set(BTreeSet::new());
        }
    }

    pub fn toggle_expanded_repo(self, id: &str) {
        self.manager.expanded.update(|expanded| {
            *expanded = match expanded {
                Some(open) if open == id => None,
                _ => Some(id.to_string()),
            };
        });
    }

    pub fn pull_repos(self, ids: Vec<String>) {
        let pullable: Vec<String> = ids
            .into_iter()
            .filter(|id| std::path::Path::new(id).join(".git").exists())
            .collect();
        if pullable.is_empty() {
            self.notify_info("Only git repositories can be pulled.");
            return;
        }
        let count = pullable.len();
        tasks().pull(&pullable);
        if count > 1 {
            self.notify_info(format!(
                "Pulling {}",
                format::plural(count, "repository", "repositories")
            ));
        }
    }

    pub fn index_repos(self, ids: &[String], job: IndexJob) {
        for id in ids {
            hub().queue_index(id, job);
        }
    }

    pub fn set_pull_every(self, ids: &[String], every: Option<Interval>) {
        let saved = ids
            .iter()
            .try_for_each(|id| hub().set_pull_every(id, every));
        if let Err(error) = saved {
            self.notify_error(format!("Could not save repositories: {error:#}"));
        }
    }

    /// Keep the repositories' indexes at `location`, or where the app's
    /// setting says with `None`; those that change place move.
    pub fn set_index_location(self, ids: &[String], location: Option<IndexLocation>) {
        if let Err(error) = hub().set_index_location(ids, location) {
            self.notify_error(format!("Could not save repositories: {error:#}"));
        }
    }

    /// Change where indexes are kept; those that change place move.
    pub fn set_index_settings(self, index: IndexSettings) {
        let mut settings = hub().settings();
        settings.index = index;
        if let Err(error) = hub().set_settings(settings) {
            self.notify_error(format!("Could not save the settings: {error:#}"));
        }
    }

    /// Offer dowse in Explorer's menus, or take it out when it is there.
    pub fn change_explorer_menu(self) {
        #[cfg(windows)]
        if let Some((exe, state)) = self.manager.explorer_state() {
            use dowse_core::app::shell::{self, State};
            let changed = match state {
                State::Installed => shell::uninstall(),
                State::Missing | State::Elsewhere => shell::install(&exe),
            };
            self.manager.forget_disk_state();
            if let Err(error) = changed {
                self.notify_error(format!("Could not change Explorer's menu: {error}"));
            }
        }
    }

    /// Pick the folder external indexes go under.
    pub fn browse_external_index_dir(self) {
        self.spawn(async move {
            let Some(path) = crate::system::pick_folder("Keep Indexes Here").await else {
                return;
            };
            act(|| {
                let mut settings = hub().settings().index;
                settings.external_dir = Some(path);
                self.set_index_settings(settings);
            });
        });
    }

    /// Add the tags in `text` to the selected repositories; `-tag` removes one.
    fn tag_selected(self, text: &str) {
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
        let result = ids.iter().try_for_each(|id| {
            let mut tags = hub().library_tags(id);
            tags.retain(|tag| !removed.contains(tag));
            for tag in &added {
                if !tags.contains(tag) {
                    tags.push(tag.clone());
                }
            }
            hub().set_tags(id, tags)
        });
        match result {
            Ok(()) => {
                self.manager.bulk_tags.set("");
                self.notify_info(format!(
                    "Tagged {}",
                    format::plural(ids.len(), "repository", "repositories")
                ));
            }
            Err(error) => self.notify_error(format!("Could not save repositories: {error:#}")),
        }
    }

    pub fn apply_bulk_tags(self) {
        let text = self.manager.bulk_tags.value();
        self.tag_selected(&text);
    }

    pub fn remove_selected(self) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        let count = ids.len();
        self.manager
            .selected
            .update(|selected| selected.retain(|id| !ids.contains(id)));
        self.remove_ids(&ids);
        self.notify_info(format!(
            "Removed {} from this workspace",
            format::plural(count, "repository", "repositories")
        ));
    }

    // ----- GitHub ---------------------------------------------------------------------

    pub fn load_github(self) {
        let github = self.manager.github;
        let owner = github.owner.value().trim().to_string();
        let owner = (!owner.is_empty()).then_some(owner);
        github.listing.set(Rc::new(Listing {
            state: ListingState::Loading,
            owner: owner.clone().unwrap_or_else(|| "your account".into()),
            ..Listing::default()
        }));
        github.selected.set(BTreeSet::new());
        let mut defaults = windows().clone_defaults();
        defaults.owner = owner.clone();
        windows().set_clone_defaults(defaults);

        let (sender, received) = async_channel::unbounded();
        if github.me.with(Option::is_none) {
            let sender = sender.clone();
            drop(blocking(move || {
                if let Ok(me) = github::current_user() {
                    sender.send_blocking(ListingEvent::Me(me)).ok();
                }
            }));
        }
        let stop = StopOnDrop::default();
        let cancel = stop.flag();
        drop(blocking(move || {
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
        }));
        github.loading.start(async move {
            let _stop = stop;
            while let Ok(event) = received.recv().await {
                // Take whatever else has arrived too, and show it at once.
                act(|| {
                    github.take(event);
                    while let Ok(event) = received.try_recv() {
                        github.take(event);
                    }
                });
            }
        });
    }

    /// Stop listing, keeping the repositories listed so far.
    pub fn stop_github(self) {
        let github = self.manager.github;
        if github.state() == ListingState::Loading {
            github.loading.stop();
            github.change_listing(|listing| listing.state = ListingState::Stopped);
        }
    }

    pub fn toggle_remote(self, full_name: &str) {
        self.manager
            .github
            .selected
            .update(|selected| toggle(selected, full_name));
    }

    /// Select every repository shown that can be cloned, or none.
    pub fn select_all_remote(self, select: bool) {
        let github = self.manager.github;
        if !select {
            github.selected.set(BTreeSet::new());
            return;
        }
        let statuses = self.remote_statuses();
        let root = self.destination_root();
        let listing = github.listing.get();
        let names: Vec<String> = github
            .visible
            .get()
            .into_iter()
            .map(|index| &listing.repos[index])
            .filter(|repo| {
                matches!(
                    self.remote_status(repo, &statuses, root.as_ref()),
                    RemoteStatus::Available | RemoteStatus::Failed(_)
                )
            })
            .map(|repo| repo.full_name.clone())
            .collect();
        github.selected.update(|selected| selected.extend(names));
    }

    /// The folder typed as the clones' destination.
    pub fn destination_root(self) -> Option<PathBuf> {
        let text = self.manager.github.destination.value().trim().to_string();
        (!text.is_empty()).then(|| PathBuf::from(text))
    }

    pub fn browse_destination(self) {
        self.spawn(async move {
            if let Some(path) = crate::system::pick_folder("Clone Here").await {
                let destination = self.manager.github.destination;
                destination.set(path.display().to_string());
            }
        });
    }

    /// Clone tasks' states, by `owner/name`: the latest task for each.
    pub fn remote_statuses(self) -> HashMap<String, RemoteStatus> {
        let mut statuses = HashMap::new();
        for info in tasks().infos() {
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
        self,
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
    pub fn clone_selected(self) {
        let Some(root) = self.destination_root() else {
            self.notify_error("Choose a folder to clone into first.");
            return;
        };
        let github = self.manager.github;
        let selected = github.selected.get();
        let mut chosen = github.listing.with(|listing| listing.repos.clone());
        chosen.retain(|repo| selected.contains(&repo.full_name));
        if chosen.is_empty() {
            return;
        }
        let extra_tags = repo::parse_tags(&github.tags.value());
        let (mode, pull_every) = (github.mode.get(), github.pull_every.get());
        windows().set_clone_defaults(CloneDefaults {
            root: Some(root.clone()),
            mode,
            owner: windows().clone_defaults().owner,
        });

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
                window: Some(self.id),
            });
        }
        let mut adopted = Vec::new();
        for (folder, tags) in present {
            match hub().adopt(&folder, &tags, pull_every) {
                Ok(id) => adopted.push(id),
                Err(error) => log::warn!("could not add {}: {error:#}", folder.display()),
            }
        }
        let already = adopted.len();
        if !adopted.is_empty() {
            self.adopt_repositories(adopted);
        }
        let queued = tasks().clone_repos(jobs);
        github.selected.set(BTreeSet::new());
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
            self.notify_info(message);
        }
    }
}

fn toggle(selected: &mut BTreeSet<String>, item: &str) {
    if !selected.remove(item) {
        selected.insert(item.to_string());
    }
}
