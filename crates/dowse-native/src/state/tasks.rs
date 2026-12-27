//! Running background tasks, shared by every window: clones and pulls, a
//! few at a time each, on threads of their own so a large clone never holds
//! up anything else. Also pulls the repositories that ask for it on their
//! interval. The books are kept by [`TaskList`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime};

use nsh_core::prelude::*;

use crate::state::hub::IndexJob;
use crate::state::work::{act, spawn_detached};
use crate::state::{hub, windows};
use dowse_core::engine::github::{self, CloneMode};
use dowse_core::engine::settings::TaskSettings;
use dowse_core::engine::sync::{self, Interval, PullOutcome};
use dowse_core::engine::tasks::{Started, TaskInfo, TaskKind, TaskList, TaskState};

/// How often repositories are checked for a pull that is due.
const SCHEDULE_INTERVAL: Duration = Duration::from_secs(60);
/// The first check after starting, once windows have opened.
const FIRST_SCHEDULE: Duration = Duration::from_secs(20);
/// Progress is passed on at most this often.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);

/// What a task does.
#[derive(Clone)]
pub enum Job {
    Clone(CloneJob),
    Pull { id: String },
}

#[derive(Clone)]
pub struct CloneJob {
    /// `owner/name`.
    pub full_name: String,
    pub destination: PathBuf,
    pub mode: CloneMode,
    /// Added to the new repository.
    pub tags: Vec<String>,
    pub pull_every: Option<Interval>,
    /// The window whose workspace the clone joins.
    pub window: Option<usize>,
}

/// The part of a job its thread does.
enum Work {
    Clone {
        full_name: String,
        destination: PathBuf,
        mode: CloneMode,
    },
    Pull {
        id: String,
    },
}

impl Job {
    fn work(&self) -> Work {
        match self {
            Self::Clone(clone) => Work::Clone {
                full_name: clone.full_name.clone(),
                destination: clone.destination.clone(),
                mode: clone.mode,
            },
            Self::Pull { id } => Work::Pull { id: id.clone() },
        }
    }
}

/// How a repository's last pull went.
#[derive(Clone, Debug, PartialEq)]
pub struct PullRecord {
    pub at: SystemTime,
    pub ok: bool,
    pub summary: String,
}

enum Message {
    Progress(Option<f32>, String),
    Finished(Result<Outcome, String>),
}

enum Outcome {
    Cloned(PathBuf),
    Pulled(PullOutcome),
}

#[derive(Clone, Copy)]
pub struct TaskHub {
    list: Signal<TaskList<Job>>,
    /// Every task's job, to run it again.
    jobs: Stored<HashMap<u64, Job>>,
    /// The latest pull of each repository, by id.
    pulls: Signal<HashMap<String, PullRecord>>,
}

impl TaskHub {
    /// Run tasks as `settings` say.
    pub fn new(settings: &TaskSettings) -> Self {
        let mut list = TaskList::default();
        set_limits(&mut list, settings);
        let hub = Self {
            list: signal_with(list, SignalEquals::Never),
            jobs: stored(HashMap::new()),
            pulls: signal(HashMap::new()),
        };
        spawn(async move {
            timer(FIRST_SCHEDULE).await;
            loop {
                act(|| hub.pull_due());
                timer(SCHEDULE_INTERVAL).await;
            }
        });
        hub
    }

    // ----- reading ---------------------------------------------------------------

    /// Whether tasks are queued or running, so the app should not quit.
    pub fn keeps_app_running(self) -> bool {
        self.list.with(TaskList::has_active)
    }

    pub fn infos(self) -> Vec<TaskInfo> {
        self.list.with(TaskList::infos)
    }

    fn info(self, id: u64) -> Option<TaskInfo> {
        self.list.with(|list| list.info(id).cloned())
    }

    pub fn active_count(self) -> usize {
        self.list.with(TaskList::active_count)
    }

    pub fn limit(self, kind: TaskKind) -> usize {
        self.list.with(|list| list.limit(kind))
    }

    pub fn last_pull(self, id: &str) -> Option<PullRecord> {
        self.pulls.with(|pulls| pulls.get(id).cloned())
    }

    /// Whether a task of `kind` works on `key`, or waits to.
    fn is_active(self, kind: TaskKind, key: &str) -> bool {
        self.list.with(|list| list.any_active(kind, key))
    }

    pub fn is_pulling(self, id: &str) -> bool {
        self.is_active(TaskKind::Pull, id)
    }

    // ----- changing ----------------------------------------------------------------

    /// Run `limit` tasks of `kind` at once, and remember it in the settings.
    /// It applies even when the settings cannot be saved.
    pub fn change_limit(self, kind: TaskKind, limit: usize) -> Result<(), String> {
        let mut settings = hub().settings();
        settings.tasks.set_limit(kind, limit);
        self.apply_settings(&settings.tasks);
        hub()
            .set_settings(settings)
            .map_err(|error| format!("Could not save the settings: {error:#}"))
    }

    /// Run as many of each kind at once as `settings` say.
    pub fn apply_settings(self, settings: &TaskSettings) {
        self.list.update(|list| set_limits(list, settings));
        self.start_ready();
    }

    /// Queue clones, skipping those already queued. Returns the new tasks' ids.
    pub fn clone_repos(self, jobs: Vec<CloneJob>) -> Vec<u64> {
        let mut ids = Vec::new();
        for job in jobs {
            let name = job.full_name.clone();
            if !self.is_active(TaskKind::Clone, &name) {
                ids.push(self.push(TaskKind::Clone, name.clone(), name, Job::Clone(job)));
            }
        }
        self.start_ready();
        ids
    }

    /// Queue pulls of repositories by id, skipping those already queued.
    pub fn pull(self, ids: &[String]) -> Vec<u64> {
        let mut tasks = Vec::new();
        for id in ids {
            if !self.is_pulling(id) {
                let job = Job::Pull { id: id.clone() };
                tasks.push(self.push(TaskKind::Pull, id.clone(), hub().name(id), job));
            }
        }
        self.start_ready();
        tasks
    }

    fn push(self, kind: TaskKind, key: String, title: String, job: Job) -> u64 {
        let mut id = 0;
        self.list
            .update(|list| id = list.push(kind, key, title, job.clone()));
        self.jobs.with(|jobs| jobs.insert(id, job));
        id
    }

    /// Cancel a task. Returns `false` when it had already finished.
    pub fn cancel(self, id: u64) -> bool {
        let mut cancelled = false;
        self.list.update(|list| cancelled = list.cancel(id));
        cancelled
    }

    pub fn cancel_all(self) -> usize {
        let mut count = 0;
        self.list.update(|list| count = list.cancel_all());
        count
    }

    /// Run a failed or cancelled task again, as a new task.
    pub fn retry(self, id: u64) {
        let job = self.jobs.with(|jobs| jobs.get(&id).cloned());
        let (Some(info), Some(job)) = (self.info(id), job) else {
            return;
        };
        if !info.state.is_finished() || self.is_active(info.kind, &info.key) {
            return;
        }
        self.push(info.kind, info.key, info.title, job);
        self.start_ready();
    }

    pub fn clear_finished(self) {
        self.list.update(|list| {
            list.clear_finished();
        });
        let kept: Vec<u64> = self.infos().iter().map(|info| info.id).collect();
        self.jobs
            .with(|jobs| jobs.retain(|id, _| kept.contains(id)));
    }

    // ----- running -------------------------------------------------------------------

    fn start_ready(self) {
        let mut ready = Vec::new();
        self.list.update(|list| ready = list.start_ready());
        for started in ready {
            log::info!("starting task {}: {}", started.id, self.title(started.id));
            self.run(started);
        }
    }

    fn title(self, id: u64) -> String {
        self.info(id).map(|info| info.title).unwrap_or_default()
    }

    /// Run the job on a thread of its own: a clone can take an hour, and
    /// the runtime's blocking threads are for short work.
    fn run(self, started: Started<Job>) {
        let Started {
            id, job, cancel, ..
        } = started;
        let (sender, receiver) = async_channel::unbounded::<Message>();
        let work = job.work();
        std::thread::Builder::new()
            .name(format!("task-{id}"))
            .spawn(move || {
                let result = work_on(&work, &cancel, &sender);
                sender.send_blocking(Message::Finished(result)).ok();
            })
            .expect("a thread for the task");

        spawn_detached(async move {
            let result = loop {
                match receiver.recv().await {
                    Ok(Message::Progress(fraction, detail)) => {
                        self.list.update(|list| list.progress(id, fraction, detail));
                    }
                    Ok(Message::Finished(result)) => break result,
                    Err(_) => break Err("the task stopped unexpectedly".into()),
                }
            };
            act(|| self.finished(id, job, result));
        });
    }

    fn finished(self, id: u64, job: Job, result: Result<Outcome, String>) {
        let message = match (&job, result) {
            (_, Err(error)) => Err(error),
            (Job::Clone(clone), Ok(Outcome::Cloned(folder))) => {
                adopt_clone(clone, &folder).map(|()| format!("cloned into {}", folder.display()))
            }
            (Job::Pull { id: repo }, Ok(Outcome::Pulled(outcome))) => {
                if matches!(outcome, PullOutcome::Updated { .. }) && hub().is_open(repo) {
                    hub().queue_index(repo, IndexJob::Update);
                }
                Ok(outcome.summary())
            }
            _ => Err("the task did something unexpected".into()),
        };
        match &message {
            Ok(message) => log::info!("task {id} ({}): {message}", self.title(id)),
            Err(error) => log::warn!("task {id} ({}) failed: {error}", self.title(id)),
        }
        self.list.update(|list| list.finish(id, message.clone()));
        let state = self.info(id).map(|info| info.state);
        self.start_ready();
        if let Job::Pull { id: repo } = job
            && !matches!(state, Some(TaskState::Cancelled))
        {
            let at = SystemTime::now();
            hub().note_pulled(&repo, at);
            let record = PullRecord {
                at,
                ok: message.is_ok(),
                summary: message.unwrap_or_else(|error| error),
            };
            self.pulls.update(|pulls| {
                pulls.insert(repo, record);
            });
        }
    }

    // ----- pulling on a schedule -------------------------------------------------------

    /// Queue a pull of every repository whose interval has passed.
    fn pull_due(self) {
        let now = SystemTime::now();
        let due: Vec<String> = hub()
            .library()
            .repos
            .iter()
            .filter(|entry| {
                entry
                    .pull_every
                    .is_some_and(|every| every.is_due(entry.pulled_at(), now))
            })
            .filter(|entry| entry.path.join(".git").exists())
            .map(|entry| entry.path.to_string_lossy().into_owned())
            .collect();
        if !due.is_empty() {
            log::info!("pulling {} repositories that are due", due.len());
            self.pull(&due);
        }
    }
}

fn set_limits(list: &mut TaskList<Job>, settings: &TaskSettings) {
    for kind in [TaskKind::Clone, TaskKind::Pull] {
        list.set_limit(kind, settings.limit(kind));
    }
}

/// Do `job`, passing progress on through `sender`.
fn work_on(
    work: &Work,
    cancel: &AtomicBool,
    sender: &async_channel::Sender<Message>,
) -> Result<Outcome, String> {
    match work {
        Work::Clone {
            full_name,
            destination,
            mode,
        } => {
            let mut last = Instant::now() - PROGRESS_INTERVAL;
            github::clone(full_name, destination, *mode, cancel, |progress| {
                if last.elapsed() >= PROGRESS_INTERVAL || progress.fraction >= 1.0 {
                    last = Instant::now();
                    let detail = if progress.detail.is_empty() {
                        progress.phase
                    } else {
                        format!("{} · {}", progress.phase, progress.detail)
                    };
                    sender
                        .send_blocking(Message::Progress(Some(progress.fraction), detail))
                        .ok();
                }
            })
            .map(|()| Outcome::Cloned(destination.clone()))
            .map_err(|error| format!("{error:#}"))
        }
        Work::Pull { id } => {
            sender
                .send_blocking(Message::Progress(None, "Fetching…".into()))
                .ok();
            sync::pull(Path::new(id), cancel)
                .map(Outcome::Pulled)
                .map_err(|error| format!("{error:#}"))
        }
    }
}

/// Register a finished clone, and add it to the workspace of the window
/// that asked for it when that window is still open.
fn adopt_clone(clone: &CloneJob, folder: &Path) -> Result<(), String> {
    let id = hub()
        .adopt(folder, &clone.tags, clone.pull_every)
        .map_err(|error| format!("cloned, but could not save it: {error:#}"))?;
    if let Some(app) = clone.window.and_then(|id| windows().app(id)) {
        app.adopt_repositories(vec![id]);
    }
    Ok(())
}
