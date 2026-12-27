//! Repositories shared by every window: the library of names and tags, their
//! indexes and change trackers, and the build queue.
//!
//! A repository is opened when the first window starts using it and closed
//! when the last one lets go, so two windows over the same repository share
//! one index, one file watcher and one build.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use nsh_core::prelude::*;

use crate::state::windows;
use crate::state::work::{Slot, act, background};
use dowse_core::app::format;
use dowse_core::diagnostics::metrics::metrics;
use dowse_core::engine::config::ConfigDir;
use dowse_core::engine::index::{self, Corpus, IndexMove, IndexStatus, IndexUpdate, RepoIndex};
use dowse_core::engine::library::{Library, LibraryEntry};
use dowse_core::engine::repo::{self, RepoInfo};
use dowse_core::engine::search::SearchSource;
use dowse_core::engine::settings::{IndexLocation, IndexPlace, Settings};
use dowse_core::engine::sync::Interval;
use dowse_core::engine::watch::ChangeTracker;

/// How often change counts and checked-out branches are refreshed.
const POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Past this many changed files, reading them all on every search costs more
/// than bringing the index up to date, which reads only those files and
/// merges them in, so that is done in the background.
const AUTO_UPDATE_CHANGES: usize = 500;
/// Files modified this long before an index was finished may have changed
/// after the build read them.
const STALE_SLACK: Duration = Duration::from_secs(10);

#[derive(Clone, Copy)]
pub struct RepoHub {
    library: Signal<Library>,
    settings: Signal<Settings>,
    files: Stored<Files>,
    /// Repositories some window or request uses, by id.
    open: Signal<HashMap<String, RepoState>>,
    /// Repositories whose builds go first: those the focused window searches.
    preferred: Stored<HashSet<String>>,
}

/// Where the library and the settings are kept.
#[derive(Clone)]
struct Files {
    library: PathBuf,
    /// Set when the library could not be read, so it is never overwritten.
    library_locked: bool,
    settings: PathBuf,
    /// Set when the settings could not be read, so they are never overwritten.
    settings_locked: bool,
}

/// One open repository and what its index is doing.
#[derive(Clone)]
struct RepoState {
    /// What the repository runs ends with it.
    owner: Owner,
    /// Loading the index, or moving it.
    load: Slot,
    build: Slot,
    info: Arc<RepoInfo>,
    /// `None` when the folder no longer exists.
    index: Option<RepoIndex>,
    corpus: Option<Arc<Corpus>>,
    activity: IndexActivity,
    /// What the queued or running build does.
    job: IndexJob,
    tracker: Option<Arc<ChangeTracker>>,
    changed_files: usize,
    /// How many windows use the repository.
    users: usize,
    /// The index is to move here from where this opens it, once no load or
    /// build uses it.
    pending_move: Option<RepoIndex>,
    /// Something the user should know about the index, such as why it was
    /// built again.
    note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexActivity {
    /// Reading the index, or walking the folder when there is none.
    Loading,
    /// Waiting for another repository's build to finish.
    Queued,
    Building,
    Idle(IndexStatus),
    Failed(String),
    /// The folder is gone; it stays registered until removed.
    Missing,
}

/// What a build does to a repository's index.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum IndexJob {
    /// Read the files that changed and merge them in; build the whole index
    /// only when there is none to start from or most files changed.
    #[default]
    Update,
    /// Read every file again.
    Rebuild,
}

impl IndexActivity {
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Loading | Self::Queued | Self::Building)
    }
}

/// A snapshot of an open repository, for rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct RepoView {
    pub info: Arc<RepoInfo>,
    pub activity: IndexActivity,
    pub changed_files: usize,
    /// Where the index is, or will be once built; `None` when the folder is
    /// gone.
    pub index_dir: Option<PathBuf>,
    pub note: Option<String>,
}

impl RepoView {
    pub fn is_busy(&self) -> bool {
        self.activity.is_busy()
    }

    /// One-line description of the index, for the status bar and the
    /// repositories page.
    pub fn index_summary(&self) -> String {
        let changed = match self.changed_files {
            0 => String::new(),
            n => format!(" · {} changed", format::plural(n, "file", "files")),
        };
        match &self.activity {
            IndexActivity::Loading => "Loading index…".into(),
            IndexActivity::Queued => "Waiting to index…".into(),
            IndexActivity::Building => "Indexing…".into(),
            IndexActivity::Missing => "Folder not found".into(),
            IndexActivity::Failed(error) => format!("Indexing failed: {error}"),
            IndexActivity::Idle(IndexStatus::Missing) => "No index yet".into(),
            IndexActivity::Idle(IndexStatus::Unusable) => "Index unusable, scanning files".into(),
            IndexActivity::Idle(IndexStatus::Ready { files, updated_at }) => format!(
                "{} indexed · updated {}{changed}",
                format::plural(*files as usize, "file", "files"),
                format::ago(*updated_at, SystemTime::now())
            ),
        }
    }
}

impl RepoHub {
    /// The hub every window shares, over the library and settings in
    /// `config`, and why they could not be read, if so.
    pub fn new(config: &ConfigDir) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let library_file = config.library_file();
        let (library, library_locked) = match Library::load(&library_file) {
            Ok(library) => (library, false),
            Err(error) => {
                log::error!("could not read the library: {error:#}");
                errors.push(format!(
                    "{error:#}. Tags will not be saved until it is fixed."
                ));
                (Library::default(), true)
            }
        };
        let settings_file = config.settings_file();
        let (settings, settings_locked) = match Settings::load(&settings_file) {
            Ok(settings) => (settings, false),
            Err(error) => {
                log::error!("could not read the settings: {error:#}");
                errors.push(format!(
                    "{error:#}. The defaults apply, and settings will not be saved until it is fixed."
                ));
                (Settings::default(), true)
            }
        };
        let external_dir = settings.index.external_dir();
        drop(blocking(move || {
            for removed in index::remove_orphaned_indexes(&external_dir) {
                log::info!(
                    "removed {}, the index of a folder that is gone",
                    index::display_path(&removed)
                );
            }
        }));
        let hub = Self {
            library: signal(library),
            settings: signal(settings),
            files: stored(Files {
                library: library_file,
                library_locked,
                settings: settings_file,
                settings_locked,
            }),
            open: signal_with(HashMap::new(), SignalEquals::Never),
            preferred: stored(HashSet::new()),
        };
        spawn(async move {
            loop {
                timer(POLL_INTERVAL).await;
                act(|| hub.refresh());
            }
        });
        (hub, errors)
    }

    // ----- the library ----------------------------------------------------------

    /// The repositories at `paths`, known to the library from now on. With
    /// `discover`, a folder holding git repositories stands for them (see
    /// [`repo::discover`]); otherwise each path is one repository. Folders
    /// that do not exist are skipped when discovering. Returns their ids
    /// without duplicates.
    pub fn register(self, paths: &[PathBuf], discover: bool) -> anyhow::Result<Vec<String>> {
        let folders: Vec<PathBuf> = if discover {
            paths
                .iter()
                .filter(|path| path.is_dir())
                .flat_map(|path| repo::discover(path))
                .collect()
        } else {
            paths.to_vec()
        };
        let mut library = self.library();
        let mut ids = Vec::new();
        for folder in folders {
            let path = repo::identity(&folder);
            library.ensure(&path);
            let id = path.to_string_lossy().into_owned();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        self.change_library(library)?;
        Ok(ids)
    }

    pub fn set_tags(self, id: &str, tags: Vec<String>) -> anyhow::Result<()> {
        if self.library_tags(id) == tags {
            return Ok(());
        }
        let mut library = self.library();
        library.set_tags(Path::new(id), tags.clone());
        let saved = self.change_library(library);
        self.change(id, |state| Arc::make_mut(&mut state.info).tags = tags);
        windows().each(|app| app.repositories_described());
        saved
    }

    /// Pull the repository every `every`, or never.
    pub fn set_pull_every(self, id: &str, every: Option<Interval>) -> anyhow::Result<()> {
        let mut library = self.library();
        if !library.set_pull_every(Path::new(id), every) {
            return Ok(());
        }
        let saved = self.change_library(library);
        self.change(id, |state| {
            Arc::make_mut(&mut state.info).pull_every = every;
        });
        windows().each(|app| app.repositories_described());
        saved
    }

    /// Note that dowse tried to pull the repository at `time`.
    pub fn note_pulled(self, id: &str, time: SystemTime) {
        let mut library = self.library();
        library.set_pulled_at(Path::new(id), time);
        self.change_library(library).ok();
    }

    /// A clone that just finished: known to the library from now on, with
    /// `tags` added to any it has and pulled every `pull_every` when given.
    /// Returns its id.
    pub fn adopt(
        self,
        folder: &Path,
        tags: &[String],
        pull_every: Option<Interval>,
    ) -> anyhow::Result<String> {
        let id = self
            .register(&[folder.to_path_buf()], false)?
            .into_iter()
            .next()
            .expect("one folder registers one repository");
        self.add_tags(&id, tags)?;
        if pull_every.is_some() {
            self.set_pull_every(&id, pull_every)?;
        }
        Ok(id)
    }

    /// Add `tags` to those the repository has.
    pub fn add_tags(self, id: &str, tags: &[String]) -> anyhow::Result<()> {
        let mut merged = self.library_tags(id);
        for tag in tags {
            if !merged.contains(tag) {
                merged.push(tag.clone());
            }
        }
        self.set_tags(id, merged)
    }

    /// Every repository known, open or not.
    pub fn library(self) -> Library {
        self.library.get()
    }

    /// What the library knows of the repository.
    pub fn entry(self, id: &str) -> Option<LibraryEntry> {
        self.library
            .with(|library| library.get(Path::new(id)).cloned())
    }

    pub fn library_tags(self, id: &str) -> Vec<String> {
        self.entry(id).map(|entry| entry.tags).unwrap_or_default()
    }

    /// What the library calls the repository, or else its id.
    pub fn name(self, id: &str) -> String {
        self.entry(id)
            .map_or_else(|| id.to_string(), |entry| entry.name)
    }

    /// Keep `library` from now on, and write it down.
    fn change_library(self, library: Library) -> anyhow::Result<()> {
        if self.library.with(|old| *old == library) {
            return Ok(());
        }
        self.library.set(library.clone());
        let files = self.files.get();
        if files.library_locked {
            return Ok(());
        }
        library.save(&files.library)
    }

    // ----- settings, and where indexes live ----------------------------------------

    pub fn settings(self) -> Settings {
        self.settings.get()
    }

    /// Keep `settings` from now on, and write them down. Indexes whose place
    /// they change move.
    pub fn set_settings(self, settings: Settings) -> anyhow::Result<()> {
        if self.settings.with(|old| *old == settings) {
            return Ok(());
        }
        let files = self.files.get();
        if files.settings_locked {
            anyhow::bail!(
                "{} could not be read, so it is not overwritten; fix or remove it first",
                files.settings.display()
            );
        }
        let before = self.index_places();
        self.settings.set(settings.clone());
        settings.save(&files.settings)?;
        self.move_indexes(before);
        Ok(())
    }

    /// The repository's own index location, `None` when it follows the app's.
    pub fn own_index_location(self, id: &str) -> Option<IndexLocation> {
        self.entry(id).and_then(|entry| entry.index_location)
    }

    /// Where the repository's index lives, by its setting and the app's.
    pub fn index_place(self, id: &str) -> IndexPlace {
        let own = self.own_index_location(id);
        self.settings.with(|settings| settings.index.place(own))
    }

    /// Keep the indexes of these repositories at `location`, or where the
    /// app's setting says with `None`, moving those that change place.
    pub fn set_index_location(
        self,
        ids: &[String],
        location: Option<IndexLocation>,
    ) -> anyhow::Result<()> {
        let before = self.index_places();
        let mut library = self.library();
        for id in ids {
            library.set_index_location(Path::new(id), location);
        }
        self.change_library(library)?;
        self.move_indexes(before);
        Ok(())
    }

    /// Where every repository's index lives now.
    fn index_places(self) -> HashMap<String, IndexPlace> {
        self.library()
            .repos
            .iter()
            .map(|entry| {
                let id = entry.path.to_string_lossy().into_owned();
                let place = self.index_place(&id);
                (id, place)
            })
            .collect()
    }

    /// Move the indexes whose place changed from `before`. Open repositories
    /// move theirs once no load or build uses it; the others at once, in the
    /// background.
    fn move_indexes(self, before: HashMap<String, IndexPlace>) {
        for (id, old_place) in before {
            let new_place = self.index_place(&id);
            if new_place == old_place {
                continue;
            }
            let root = PathBuf::from(&id);
            let (Ok(old), Ok(new)) = (
                RepoIndex::open_in(&root, &old_place),
                RepoIndex::open_in(&root, &new_place),
            ) else {
                continue;
            };
            if self.is_open(&id) {
                self.change(&id, |state| {
                    // A move still waiting knows where the index really is.
                    state.pending_move.get_or_insert(old);
                    state.index = Some(new);
                });
            } else {
                drop(blocking(move || {
                    log_move(&id, &new, new.move_from(&old));
                }));
            }
        }
        self.start_pending_moves();
    }

    /// Move the indexes of open repositories that wait to move and that no
    /// load or build uses, then load them from their new place.
    fn start_pending_moves(self) {
        let ready = self.open_where(|state| {
            state.pending_move.is_some()
                && !matches!(
                    state.activity,
                    IndexActivity::Loading | IndexActivity::Building
                )
        });
        for id in ready {
            let moving = self.change(&id, |state| {
                let (old, new) = (state.pending_move.take()?, state.index.clone()?);
                state.activity = IndexActivity::Loading;
                Some((old, new, state.load))
            });
            let Some((old, new, load)) = moving.flatten() else {
                continue;
            };
            let corpus = self.let_go(&id);
            load.start(async move {
                let moved = background({
                    let id = id.clone();
                    move || {
                        if let Some(corpus) = corpus {
                            wait_for_readers(corpus);
                        }
                        let moved = new.move_from(&old);
                        log_move(&id, &new, moved.clone());
                        moved
                    }
                })
                .await;
                act(|| {
                    self.change(&id, |state| {
                        state.note = match moved {
                            IndexMove::Kept(reason) => Some(format!(
                                "The index could not be moved ({reason}), so it was built again here; the old one was left where it was."
                            )),
                            _ => None,
                        };
                    });
                    self.load(&id);
                });
            });
        }
    }

    // ----- opening and closing --------------------------------------------------

    /// Whether some window or request has the repository open.
    pub fn is_open(self, id: &str) -> bool {
        self.open.with(|open| open.contains_key(id))
    }

    /// Start using a repository, opening it for the first user. Ids come from
    /// [`Self::register`].
    pub fn acquire(self, id: &str) {
        if self.change(id, |state| state.users += 1).is_some() {
            return;
        }
        let path = Path::new(id);
        let mut library = self.library();
        library.ensure(path);
        self.change_library(library).ok();
        let Some(entry) = self.entry(id) else {
            return;
        };
        log::info!("opening {}", entry.path.display());
        let state = RepoState::open(&entry, &self.index_place(id));
        self.open.update(|open| {
            open.insert(id.to_string(), state);
        });
        self.load(id);
    }

    /// Stop using a repository, closing it when no window uses it any more.
    pub fn release(self, id: &str) {
        let users = self.change(id, |state| {
            state.users -= 1;
            state.users
        });
        if users != Some(0) {
            return;
        }
        log::info!("closing {id}");
        self.open.update(|open| {
            if let Some(state) = open.remove(id) {
                state.owner.dispose();
            }
        });
        self.start_next_build();
    }

    /// Change what is known of the repository, when it is open.
    fn change<R>(self, id: &str, f: impl FnOnce(&mut RepoState) -> R) -> Option<R> {
        if !self.is_open(id) {
            return None;
        }
        let mut result = None;
        self.open.update(|open| result = open.get_mut(id).map(f));
        result
    }

    // ----- reading -------------------------------------------------------------

    pub fn info(self, id: &str) -> Option<Arc<RepoInfo>> {
        self.open
            .with(|open| open.get(id).map(|state| state.info.clone()))
    }

    /// Snapshots of the open repositories among `ids`, sorted by name.
    pub fn views(self, ids: &[String]) -> Vec<RepoView> {
        let mut views: Vec<RepoView> = self.open.with(|open| {
            let states = ids.iter().filter_map(|id| open.get(id));
            states.map(RepoState::view).collect()
        });
        views.sort_by_key(|view| view.info.name.to_lowercase());
        views
    }

    /// A snapshot of the repository, when it is open.
    pub fn view(self, id: &str) -> Option<RepoView> {
        self.open.with(|open| open.get(id).map(RepoState::view))
    }

    /// Snapshots of every open repository, sorted by name.
    pub fn open_views(self) -> Vec<RepoView> {
        self.views(&self.open_where(|_| true))
    }

    /// The ids of the open repositories `wanted` picks.
    fn open_where(self, wanted: impl Fn(&RepoState) -> bool) -> Vec<String> {
        self.open.with(|open| {
            open.iter()
                .filter(|(_, state)| wanted(state))
                .map(|(id, _)| id.clone())
                .collect()
        })
    }

    /// What a search over `ids` reads, and whether one of them is still
    /// loading and will announce its files later.
    pub fn search_sources(self, ids: &[String]) -> (Vec<SearchSource>, bool) {
        self.open.with(|open| {
            let mut states: Vec<&RepoState> = ids.iter().filter_map(|id| open.get(id)).collect();
            states.sort_by_key(|state| state.info.name.to_lowercase());
            let waiting = states
                .iter()
                .any(|state| state.corpus.is_none() && state.activity.is_busy());
            let sources = states
                .into_iter()
                .filter_map(|state| {
                    Some(SearchSource {
                        repo: state.info.clone(),
                        corpus: state.corpus.clone()?,
                        changed: state
                            .tracker
                            .as_ref()
                            .map(|tracker| tracker.changes())
                            .unwrap_or_default(),
                    })
                })
                .collect();
            (sources, waiting)
        })
    }

    // ----- indexes -------------------------------------------------------------

    /// Build these repositories first when several are waiting.
    pub fn prefer(self, ids: Vec<String>) {
        self.preferred.replace(ids.into_iter().collect());
    }

    /// Load the repository's index (or walk it when there is none), then
    /// queue a build if it has no usable index. Files that differ from the
    /// index, changed while nothing watched them, count as changed, so
    /// searches read them.
    fn load(self, id: &str) {
        let loading = self.change(id, |state| {
            let index = state.index.clone()?;
            state.activity = IndexActivity::Loading;
            Some((index, state.tracker.clone(), state.load))
        });
        let Some((index, tracker, load)) = loading.flatten() else {
            return;
        };
        let id = id.to_string();
        load.start(async move {
            let (status, corpus, stale, elapsed) = background(move || {
                let started = Instant::now();
                let status = index.index_status();
                let corpus = index.load_corpus();
                let stale = match (&status, &tracker) {
                    (IndexStatus::Ready { updated_at, .. }, Some(tracker))
                        if corpus.is_indexed() =>
                    {
                        // The index's file stamps also reveal deleted
                        // files, and moved ones that kept their times.
                        let stale = index
                            .stale_files()
                            .unwrap_or_else(|| index.modified_since(*updated_at - STALE_SLACK));
                        let count = stale.len();
                        tracker.note(stale);
                        count
                    }
                    _ => 0,
                };
                (status, corpus, stale, started.elapsed())
            })
            .await;
            metrics().record_index_load(elapsed);
            log::info!(
                "loaded {id} in {elapsed:.0?}: {} files, {}",
                corpus.file_count(),
                if corpus.is_indexed() {
                    format!("indexed, {stale} modified since")
                } else {
                    "scanned, no usable index".into()
                }
            );
            act(|| {
                let needs_index = !matches!(status, IndexStatus::Ready { .. });
                self.change(&id, |state| {
                    state.corpus = Some(Arc::new(corpus));
                    state.count_changes();
                    state.activity = IndexActivity::Idle(status);
                });
                if needs_index {
                    self.queue_index(&id, IndexJob::Update);
                } else {
                    self.start_pending_moves();
                }
                windows().each(|app| app.search_again_over(&id));
            });
        });
    }

    /// Ask for `job` to be done to the repository's index once no other
    /// build runs. A rebuild asked for while an update waits replaces it.
    pub fn queue_index(self, id: &str, job: IndexJob) {
        self.change(id, |state| match state.activity {
            _ if state.index.is_none() => {}
            IndexActivity::Building => {}
            IndexActivity::Queued => state.job = state.job.max(job),
            _ => {
                state.activity = IndexActivity::Queued;
                state.job = job;
            }
        });
        self.start_next_build();
    }

    /// Builds run one at a time: each already uses every core, and several at
    /// once would only compete for memory and disk. Preferred repositories go
    /// first.
    fn start_next_build(self) {
        self.start_pending_moves();
        let building = |state: &RepoState| state.activity == IndexActivity::Building;
        if !self.open_where(building).is_empty() {
            return;
        }
        let preferred = self.preferred.get();
        let next = self.open.with(|open| {
            open.iter()
                .filter(|(_, state)| state.activity == IndexActivity::Queued)
                .max_by_key(|(id, state)| {
                    (
                        preferred.contains(*id),
                        std::cmp::Reverse(state.info.name.to_lowercase()),
                    )
                })
                .map(|(id, _)| id.clone())
        });
        if let Some(id) = next {
            self.build(&id);
        }
    }

    fn build(self, id: &str) {
        let building = self.change(id, |state| {
            let index = state.index.clone()?;
            state.activity = IndexActivity::Building;
            Some((index, state.job, state.tracker.clone(), state.build))
        });
        let Some((index, job, tracker, build)) = building.flatten() else {
            return;
        };
        // Taken before the build walks the folder: changes made after it may
        // not be in the new index, so they are kept.
        let mark = tracker.as_ref().map(|tracker| tracker.mark());
        let forget_built = move |state: &mut RepoState| {
            if let (Some(tracker), Some(mark)) = (tracker, mark) {
                tracker.forget_before(mark);
                state.count_changes();
            }
        };
        let id = id.to_string();
        match job {
            IndexJob::Update => log::info!("updating the index of {id}"),
            IndexJob::Rebuild => log::info!("rebuilding the index of {id}"),
        }
        let started = Instant::now();
        build.start(async move {
            let builder = index.clone();
            let update = background(move || match job {
                IndexJob::Update => builder.update_index(),
                IndexJob::Rebuild => builder.build_index().map(|staged| IndexUpdate::Rebuilt {
                    staged,
                    reason: "a rebuild was asked for".into(),
                }),
            })
            .await;
            let (staged, merged) = match update {
                Err(error) => {
                    log::error!("indexing {id} failed: {error:#}");
                    metrics().record_index_build(started.elapsed(), false);
                    act(|| {
                        self.change(&id, |state| {
                            state.activity = IndexActivity::Failed(format!("{error:#}"));
                        });
                        self.start_next_build();
                    });
                    return;
                }
                Ok(IndexUpdate::UpToDate) => {
                    log::info!(
                        "the index of {id} is up to date, checked in {:.1?}",
                        started.elapsed()
                    );
                    metrics().record_index_update(started.elapsed());
                    let status = background(move || index.index_status()).await;
                    act(|| {
                        self.change(&id, |state| {
                            forget_built(state);
                            state.activity = IndexActivity::Idle(status);
                        });
                        self.start_next_build();
                    });
                    return;
                }
                Ok(IndexUpdate::Merged { staged, changes }) => {
                    log::info!(
                        "merging into the index of {id}: {} modified, {} added, {} deleted",
                        changes.modified,
                        changes.added,
                        changes.deleted
                    );
                    (staged, true)
                }
                Ok(IndexUpdate::Rebuilt { staged, reason }) => {
                    log::info!("built the whole index of {id}: {reason}");
                    (staged, false)
                }
            };

            // Let go of the old index so its files can be replaced; windows
            // stop the searches reading it, and search again once the new one
            // loads.
            let old = act(|| self.let_go(&id));
            let (published, status, corpus) = background(move || {
                if let Some(old) = old {
                    wait_for_readers(old);
                }
                let published = staged.publish();
                (published, index.index_status(), index.load_corpus())
            })
            .await;

            let activity = match &published {
                Ok(()) => {
                    if merged {
                        metrics().record_index_update(started.elapsed());
                    } else {
                        metrics().record_index_build(started.elapsed(), true);
                    }
                    log::info!(
                        "{} {id} in {:.1?}: {} files",
                        if merged { "updated" } else { "indexed" },
                        started.elapsed(),
                        corpus.file_count()
                    );
                    IndexActivity::Idle(status)
                }
                Err(error) => {
                    log::error!("publishing the index of {id} failed: {error:#}");
                    metrics().record_index_build(started.elapsed(), false);
                    IndexActivity::Failed(format!("{error:#}"))
                }
            };
            act(|| {
                self.change(&id, |state| {
                    state.corpus = Some(Arc::new(corpus));
                    if published.is_ok() {
                        forget_built(state);
                    }
                    state.activity = activity;
                });
                self.start_next_build();
                windows().each(|app| app.search_again_over(&id));
            });
        });
    }

    /// Take the repository's files from the searches that read them, as when
    /// its index is about to be replaced: Windows refuses to replace
    /// memory-mapped files.
    fn let_go(self, id: &str) -> Option<Arc<Corpus>> {
        let corpus = self.change(id, |state| state.corpus.take());
        windows().each(|app| app.release_corpus(id));
        corpus.flatten()
    }

    // ----- keeping current -----------------------------------------------------

    /// Keep change counts and branches current, and bring the indexes of
    /// repositories that changed a lot up to date.
    fn refresh(self) {
        let mut branch_moved = false;
        for (id, state) in self.open.get() {
            let count = state.changes();
            if count != state.changed_files {
                self.change(&id, |state| state.changed_files = count);
            }
            let branch = repo::current_branch(&state.info.root);
            if branch != state.info.branch {
                log::info!(
                    "{id} switched to branch {}",
                    branch.as_deref().unwrap_or("(none)")
                );
                self.change(&id, |state| Arc::make_mut(&mut state.info).branch = branch);
                branch_moved = true;
            }
            let ready = matches!(
                state.activity,
                IndexActivity::Idle(IndexStatus::Ready { .. })
            );
            let exists = state
                .index
                .as_ref()
                .is_some_and(|index| index.index_exists());
            if ready && !exists {
                log::warn!("the index of {id} was deleted; building it again");
                self.change(&id, |state| {
                    state.note = Some(deleted_note(state.index_dir_is_in_repo()));
                });
                // Searches go back to reading the folder until the new index
                // is built; what is left of the old one is let go so it can
                // be replaced.
                self.let_go(&id);
                self.load(&id);
            } else if ready && count >= AUTO_UPDATE_CHANGES {
                log::info!("{count} files changed in {id}; updating its index");
                self.queue_index(&id, IndexJob::Update);
            }
        }
        if branch_moved {
            windows().each(|app| app.repositories_described());
        }
    }
}

impl RepoState {
    fn open(entry: &LibraryEntry, place: &IndexPlace) -> Self {
        let index = RepoIndex::open_in(&entry.path, place).ok();
        let tracker = index
            .as_ref()
            .and_then(|index| {
                ChangeTracker::start(index.root())
                    .inspect_err(|error| {
                        log::warn!("not watching {}: {error}", entry.path.display());
                    })
                    .ok()
            })
            .map(Arc::new);
        if index.is_none() {
            log::warn!("{} does not exist", entry.path.display());
        }
        let (owner, (load, build)) = nsh_core::element::create_root(|| (Slot::new(), Slot::new()));
        Self {
            owner,
            load,
            build,
            info: Arc::new(RepoInfo {
                id: entry.path.to_string_lossy().into_owned(),
                name: entry.name.clone(),
                root: entry.path.clone(),
                branch: repo::current_branch(&entry.path),
                tags: entry.tags.clone(),
                pull_every: entry.pull_every,
            }),
            activity: if index.is_some() {
                IndexActivity::Loading
            } else {
                IndexActivity::Missing
            },
            index,
            corpus: None,
            job: IndexJob::default(),
            tracker,
            changed_files: 0,
            users: 1,
            pending_move: None,
            note: None,
        }
    }

    /// How many files changed since the index was built.
    fn changes(&self) -> usize {
        self.tracker
            .as_ref()
            .map_or(0, |tracker| tracker.changed_count())
    }

    fn count_changes(&mut self) {
        self.changed_files = self.changes();
    }

    /// Whether the index lives in the repository's own `.tgrep`.
    fn index_dir_is_in_repo(&self) -> bool {
        self.index
            .as_ref()
            .is_some_and(|index| index.index_dir().starts_with(index.root()))
    }

    fn view(&self) -> RepoView {
        RepoView {
            info: self.info.clone(),
            activity: self.activity.clone(),
            changed_files: self.changed_files,
            index_dir: self
                .index
                .as_ref()
                .map(|index| index.index_dir().to_path_buf()),
            note: self.note.clone(),
        }
    }
}

/// Why a repository's index was built again after it vanished.
fn deleted_note(in_repo: bool) -> String {
    let mut note = "The index was deleted outside dowse, so it was built again.".to_string();
    if in_repo {
        note.push_str(
            " If cleaning the repository deletes it, keep the index outside the repository instead.",
        );
    }
    note
}

fn log_move(id: &str, new: &RepoIndex, moved: IndexMove) {
    let to = index::display_path(new.index_dir());
    match moved {
        IndexMove::NothingToMove => {
            log::info!("{id} has no index to move; it will be built in {to}")
        }
        IndexMove::Moved => log::info!("moved the index of {id} to {to}"),
        IndexMove::AlreadyThere => {
            log::info!("{id} already had an index in {to}; removed the old one")
        }
        IndexMove::Kept(reason) => {
            log::warn!("kept the index of {id} where it was: {reason}; it will be built in {to}")
        }
    }
}

/// Wait until in-flight searches drop their handles to an index, so its files
/// can be replaced. Each search checks its cancel flag between files, so this
/// is quick.
fn wait_for_readers(corpus: Arc<Corpus>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while Arc::strong_count(&corpus) > 1 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
}
