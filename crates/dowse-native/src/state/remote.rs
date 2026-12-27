//! Answering the command line. `dowse search`, `dowse repos` and the rest
//! reach the running app over its socket (see [`dowse_core::ipc`]), so they share
//! its warm indexes and file watchers, and what they do shows in the
//! developer tools.
//!
//! Repositories a request covers are opened in the hub as they would be for
//! a window, and stay open for a while after the last request, so an agent's
//! next query is fast too. With no windows open, the app keeps running for
//! the command line until it has been idle for as long.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use crate::entity::*;
use async_channel::Sender;

use crate::state::devtools;
use crate::state::hub::{IndexActivity, IndexJob, RepoHub};
use crate::state::tasks::{CloneJob, TaskHub};
use crate::state::windows::Windows;
use dowse_core::diagnostics::log as app_log;
use dowse_core::diagnostics::metrics::{Origin, SearchRecord, metrics};
use dowse_core::engine::github::{self, CloneMode};
use dowse_core::engine::index::{IndexStatus, RepoIndex};
use dowse_core::engine::query::CompiledQuery;
use dowse_core::engine::repo::{self, RepoInfo};
use dowse_core::engine::search::{self, SearchLimits};
use dowse_core::engine::session::CloneDefaults;
use dowse_core::engine::settings::IndexLocation;
use dowse_core::engine::sync::Interval;
use dowse_core::engine::table::ResultTable;
use dowse_core::engine::tasks::TaskState;
use dowse_core::ipc::protocol::{
    AppStatus, Frame, LocationChange, LogsRequest, RepoStatus, Request, RequestEnvelope, ScopeSpec,
    SearchRequest, SearchResponse, SettingValue,
};

/// How long repositories opened for the command line stay open after their
/// last request, and how long a windowless app waits for the next request
/// before quitting.
const IDLE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// How often idle repositories are closed.
const SWEEP_INTERVAL: Duration = Duration::from_secs(30);
/// How often a request waiting on the hub looks again.
const WAIT_STEP: Duration = Duration::from_millis(25);
/// How long a search waits for its repositories to load.
const LOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// How often `dowse dev logs --follow` looks for new records.
const FOLLOW_INTERVAL: Duration = Duration::from_millis(200);

pub struct Remote {
    started: Instant,
    last_request: Option<Instant>,
    /// Repositories held open for the command line, by id, with when a
    /// request last used each.
    leases: HashMap<String, Instant>,
    _sweep: Task<()>,
}

impl Remote {
    pub fn init(cx: &mut App) {
        let sweep = cx.spawn(async move |cx| {
            loop {
                cx.timer(SWEEP_INTERVAL).await;
                cx.update(Self::sweep);
            }
        });
        cx.set_global(Self {
            started: Instant::now(),
            last_request: None,
            leases: HashMap::new(),
            _sweep: sweep,
        });
    }

    /// The app started for the command line, with no windows: count that as
    /// a request, so it waits for the next one before quitting.
    pub fn started_in_background(cx: &mut App) {
        cx.global_mut(|remote: &mut Self| remote.last_request = Some(Instant::now()));
    }

    /// Whether the app should keep running with no windows open.
    pub fn keeps_app_running(cx: &App) -> bool {
        cx.global(|remote: &Self| remote.last_request)
            .is_some_and(|last| last.elapsed() < IDLE_TIMEOUT)
    }

    /// Close repositories no request used lately, and quit a windowless app
    /// nobody asks anything of.
    fn sweep(cx: &mut App) {
        let idle = cx.global_mut(|remote: &mut Self| {
            let idle: Vec<String> = remote
                .leases
                .iter()
                .filter(|(_, used)| used.elapsed() >= IDLE_TIMEOUT)
                .map(|(id, _)| id.clone())
                .collect();
            for id in &idle {
                remote.leases.remove(id);
            }
            idle
        });
        if !idle.is_empty() {
            let hub = RepoHub::global(cx);
            hub.update(cx, |hub, cx| {
                for id in &idle {
                    hub.release(id, cx);
                }
            });
        }
        if Windows::count(cx) == 0
            && !Self::keeps_app_running(cx)
            && !TaskHub::keeps_app_running(cx)
            && !devtools::is_open(cx)
        {
            log::info!("no windows and no command-line requests for a while; quitting");
            crate::system::quit();
        }
    }

    /// Hold `repos` open for the command line, opening those not yet open.
    fn lease(repos: &[Arc<RepoInfo>], cx: &mut App) {
        let now = Instant::now();
        let opening: Vec<String> = cx.global_mut(|remote: &mut Self| {
            repos
                .iter()
                .filter(|repo| remote.leases.insert(repo.id.clone(), now).is_none())
                .map(|repo| repo.id.clone())
                .collect()
        });
        if !opening.is_empty() {
            let hub = RepoHub::global(cx);
            hub.update(cx, |hub, cx| {
                for id in &opening {
                    hub.acquire(id, cx);
                }
            });
        }
    }
}

/// Carry out a command-line request, answering on `reply`.
pub fn handle(envelope: RequestEnvelope, reply: Sender<Frame>, cx: &mut App) {
    cx.global_mut(|remote: &mut Remote| remote.last_request = Some(Instant::now()));
    log::info!("command line: {}", describe(&envelope.request));
    metrics().count_request(kind(&envelope.request));
    let cwd = envelope.cwd;
    let result = match envelope.request {
        Request::Search(request) => {
            search(request, &cwd, reply.clone(), cx);
            Ok(Vec::new())
        }
        Request::Repos(scope) => repos(&scope, &cwd, cx).map(|repos| vec![Frame::Repos(repos)]),
        Request::Status => Ok(vec![Frame::Status(status(cx))]),
        Request::Metrics => Ok(vec![Frame::Metrics(Box::new(metrics().snapshot()))]),
        Request::OpenDevTools => {
            devtools::open(cx);
            Ok(vec![Frame::Message("opened the developer tools".into())])
        }
        Request::AddRepos { folders, tags } => add_repos(&folders, &tags, cx),
        Request::Tag { repo, add, remove } => tag(&repo, &add, &remove, &cwd, cx),
        Request::Clone {
            repos,
            root,
            mode,
            tags,
            pull_every,
            wait,
        } => {
            let job = CloneRequest {
                repos,
                root,
                mode,
                tags,
                pull_every,
            };
            clone(job, wait, reply.clone(), cx);
            Ok(Vec::new())
        }
        Request::Pull { repos, scope, wait } => {
            pull(&repos, &scope, wait, &cwd, reply.clone(), cx);
            Ok(Vec::new())
        }
        Request::SetPullEvery { repos, every } => set_pull_every(&repos, every, &cwd, cx),
        Request::IndexLocation { repos, change } => index_location(&repos, change, &cwd, cx),
        Request::Settings { set, unset } => settings(&set, &unset, cx),
        Request::Tasks { wait } => {
            tasks(wait, reply.clone(), cx);
            Ok(Vec::new())
        }
        Request::CancelTasks { ids, all } => Ok(vec![cancel_tasks(&ids, all, cx)]),
        Request::Index { scope, wait, full } => {
            let job = if full {
                IndexJob::Rebuild
            } else {
                IndexJob::Update
            };
            index(&scope, wait, job, &cwd, reply.clone(), cx);
            Ok(Vec::new())
        }
        Request::Logs(request) => {
            logs(request, reply.clone(), cx);
            Ok(Vec::new())
        }
        Request::Quit => {
            reply
                .send_blocking(Frame::Message("dowse quit".into()))
                .ok();
            reply.send_blocking(Frame::Done).ok();
            // Let the connection write the answer first.
            cx.spawn(async move |cx| {
                cx.timer(WAIT_STEP).await;
                cx.update(|_| crate::system::quit());
            })
            .detach();
            Ok(Vec::new())
        }
    };
    // Requests that answer later took `reply` along; the rest answer now.
    match result {
        Ok(frames) if frames.is_empty() => {}
        Ok(frames) => {
            for frame in frames {
                reply.send_blocking(frame).ok();
            }
            reply.send_blocking(Frame::Done).ok();
        }
        Err(error) => {
            reply.send_blocking(Frame::Error(error)).ok();
        }
    }
}

/// A request's kind, for counting.
fn kind(request: &Request) -> &'static str {
    match request {
        Request::Search(_) => "search",
        Request::Repos(_) => "repos",
        Request::Status => "status",
        Request::AddRepos { .. } => "repos add",
        Request::Tag { .. } => "repos tag",
        Request::Clone { .. } => "repos clone",
        Request::Pull { .. } => "repos pull",
        Request::SetPullEvery { .. } => "repos sync",
        Request::IndexLocation { .. } => "repos index-location",
        Request::Settings { .. } => "settings",
        Request::Tasks { .. } => "tasks",
        Request::CancelTasks { .. } => "tasks cancel",
        Request::Index { .. } => "index",
        Request::Logs(_) => "dev logs",
        Request::Metrics => "dev metrics",
        Request::OpenDevTools => "dev open",
        Request::Quit => "quit",
    }
}

/// A request in a few words, for the log.
fn describe(request: &Request) -> String {
    match request {
        Request::Search(search) => format!("search {:?}", search.query.pattern),
        Request::Repos(_) => "repos".into(),
        Request::Status => "status".into(),
        Request::AddRepos { folders, .. } => format!("add {} folders", folders.len()),
        Request::Tag { repo, .. } => format!("tag {repo}"),
        Request::Clone { repos, .. } => format!("clone {} repositories", repos.len()),
        Request::Pull { repos, .. } => format!("pull {}", repos.join(", ")),
        Request::SetPullEvery { repos, every } => format!(
            "pull {} {}",
            repos.join(", "),
            every.map_or("never".to_string(), |every| format!("every {every}"))
        ),
        Request::IndexLocation { repos, change } => match change {
            None => format!("where {} keep their indexes", repos.join(", ")),
            Some(change) => format!("keep the indexes of {} {change:?}", repos.join(", ")),
        },
        Request::Settings { set, unset } => {
            if set.is_empty() && unset.is_empty() {
                "settings".into()
            } else {
                format!("set {set:?}, unset {unset:?}")
            }
        }
        Request::Tasks { .. } => "tasks".into(),
        Request::CancelTasks { .. } => "cancel tasks".into(),
        Request::Index { .. } => "index".into(),
        Request::Logs(_) => "logs".into(),
        Request::Quit => "quit".into(),
        Request::Metrics => "metrics".into(),
        Request::OpenDevTools => "open the developer tools".into(),
    }
}

/// The repositories `scope` covers, or why there are none.
fn select(scope: &ScopeSpec, cwd: &Path, cx: &App) -> Result<Vec<Arc<RepoInfo>>, String> {
    let hub = RepoHub::global(cx);
    let repos = scope.select(
        hub.read(cx).library(),
        cwd,
        &Windows::config(cx),
        &Windows::recent(cx),
    )?;
    if repos.is_empty() {
        return Err(if scope.is_everything() {
            "dowse knows no repositories yet; add some with `dowse repos add <folder>`".into()
        } else {
            "no repositories match; `dowse repos` lists them with their tags".into()
        });
    }
    Ok(repos)
}

// ----- search -------------------------------------------------------------------

fn search(request: SearchRequest, cwd: &Path, reply: Sender<Frame>, cx: &mut App) {
    let fail = |error: String| {
        reply.send_blocking(Frame::Error(error)).ok();
    };
    let compiled = match CompiledQuery::new(&request.query) {
        Ok(compiled) => compiled,
        Err(error) => return fail(format!("invalid query: {error}")),
    };
    let repos = match select(&request.scope, cwd, cx) {
        Ok(repos) => repos,
        Err(error) => return fail(error),
    };
    Remote::lease(&repos, cx);
    let ids: Vec<String> = repos.iter().map(|repo| repo.id.clone()).collect();
    cx.spawn(async move |cx| {
        wait_until_loaded(&ids, cx).await;
        let (sources, notes) = cx.update(|cx| {
            let hub = RepoHub::global(cx);
            let hub = hub.read(cx);
            (hub.search_sources(&ids).0, source_notes(&hub, &ids))
        });
        let limits = SearchLimits {
            context_lines: request.context,
            max_lines_per_file: request.max_per_file.max(1),
            ..SearchLimits::default()
        };
        let response = cx
            .background_spawn(move || {
                let outcome = search::search(&sources, &compiled, &limits, &AtomicBool::new(false));
                metrics().record_search(SearchRecord::new(
                    Origin::Cli,
                    &request.query.pattern,
                    &outcome,
                ));
                let mut response = SearchResponse::new(&outcome, request.limit, request.files_only);
                if let Some(format) = request.table {
                    let visible: Vec<usize> = (0..outcome.files.len()).collect();
                    let table = ResultTable::new(&outcome.files, &visible, &compiled.matcher);
                    let order: Vec<usize> = (0..table.rows.len()).collect();
                    response.table = Some(table.export(&order, format));
                }
                response.notes = notes;
                response
            })
            .await;
        reply.send(Frame::Search(Box::new(response))).await.ok();
        reply.send(Frame::Done).await.ok();
    })
    .detach();
}

/// Wait until none of `ids` is still reading its index or walking its
/// folder, so a search covers every file.
async fn wait_until_loaded(ids: &[String], cx: &mut AsyncApp) {
    let deadline = Instant::now() + LOAD_TIMEOUT;
    while Instant::now() < deadline {
        let loading = cx.update(|cx| {
            let hub = RepoHub::global(cx);
            let hub = hub.read(cx);
            ids.iter().any(|id| {
                hub.view(id)
                    .is_some_and(|view| view.activity == IndexActivity::Loading)
            })
        });
        if !loading {
            return;
        }
        cx.timer(WAIT_STEP).await;
    }
}

/// What a reader of search results should know about the repositories
/// searched.
fn source_notes(hub: &RepoHub, ids: &[String]) -> Vec<String> {
    ids.iter()
        .filter_map(|id| hub.view(id))
        .filter_map(|view| {
            let name = &view.info.name;
            match &view.activity {
                IndexActivity::Missing => Some(format!("{name}: folder not found, not searched")),
                IndexActivity::Failed(error) => Some(format!(
                    "{name}: indexing failed ({error}); searched what could be read"
                )),
                IndexActivity::Idle(IndexStatus::Missing | IndexStatus::Unusable)
                | IndexActivity::Queued
                | IndexActivity::Building => {
                    Some(format!("{name}: no index yet, so its files were scanned"))
                }
                IndexActivity::Loading => Some(format!("{name}: still loading, not searched")),
                IndexActivity::Idle(IndexStatus::Ready { .. }) => None,
            }
        })
        .collect()
}

// ----- repositories -------------------------------------------------------------

fn repos(scope: &ScopeSpec, cwd: &Path, cx: &App) -> Result<Vec<RepoStatus>, String> {
    let repos = select(scope, cwd, cx)?;
    let hub = RepoHub::global(cx);
    let hub = hub.read(cx);
    Ok(repos.iter().map(|info| repo_status(&hub, info)).collect())
}

fn repo_status(hub: &RepoHub, info: &RepoInfo) -> RepoStatus {
    let (activity, changed_files) = match hub.view(&info.id) {
        Some(view) => (Some(view.activity), view.changed_files),
        None => (None, 0),
    };
    // What the index on disk says, whether or not the app has it open.
    let place = hub.index_place(&info.id);
    let on_disk_index = RepoIndex::open_in(&info.root, &place).ok();
    let on_disk = on_disk_index.as_ref().map(|index| index.index_status());
    let (index, error) = match &activity {
        None if on_disk.is_none() => ("not-found", None),
        None => ("closed", None),
        Some(IndexActivity::Loading) => ("loading", None),
        Some(IndexActivity::Queued) => ("queued", None),
        Some(IndexActivity::Building) => ("building", None),
        Some(IndexActivity::Missing) => ("not-found", None),
        Some(IndexActivity::Failed(error)) => ("failed", Some(error.clone())),
        Some(IndexActivity::Idle(IndexStatus::Missing)) => ("missing", None),
        Some(IndexActivity::Idle(IndexStatus::Unusable)) => ("unusable", None),
        Some(IndexActivity::Idle(IndexStatus::Ready { .. })) => ("ready", None),
    };
    let (files, indexed_at_ms) = match on_disk {
        Some(IndexStatus::Ready { files, updated_at }) => (
            Some(files),
            updated_at
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|elapsed| elapsed.as_millis() as u64),
        ),
        _ => (None, None),
    };
    RepoStatus {
        name: info.name.clone(),
        path: info.root.clone(),
        branch: info.branch.clone(),
        tags: info.tags.clone(),
        index: index.into(),
        error,
        files,
        indexed_at_ms,
        changed_files,
        pull_every: info.pull_every,
        index_location: Some(place.location()),
        index_dir: on_disk_index.map(|index| index.index_dir().to_path_buf()),
    }
}

fn add_repos(
    folders: &[std::path::PathBuf],
    tags: &[String],
    cx: &mut App,
) -> Result<Vec<Frame>, String> {
    let hub = RepoHub::global(cx);
    let ids = hub
        .update(cx, |hub, _| hub.register(folders, true))
        .map_err(|error| format!("{error:#}"))?;
    if ids.is_empty() {
        return Err("found no folders to add".into());
    }
    if !tags.is_empty() {
        hub.update(cx, |hub, cx| {
            for id in &ids {
                let mut merged = hub.library_tags(id);
                for tag in tags {
                    if !merged.contains(tag) {
                        merged.push(tag.clone());
                    }
                }
                hub.set_tags(id, merged, cx)?;
            }
            anyhow::Ok(())
        })
        .map_err(|error| format!("{error:#}"))?;
    }
    let names: Vec<String> = ids
        .iter()
        .map(|id| hub.read(cx).library_name(id).unwrap_or_else(|| id.clone()))
        .collect();
    Ok(vec![Frame::Message(format!(
        "{} in the library: {}",
        dowse_core::app::format::plural(names.len(), "repository", "repositories"),
        names.join(", ")
    ))])
}

/// The id of the library's repository called `repo`, or at that path.
fn resolve(repo: &str, cwd: &Path, cx: &App) -> Result<String, String> {
    let hub = RepoHub::global(cx);
    let hub = hub.read(cx);
    let library = hub.library();
    let by_path = repo::identity(&cwd.join(repo));
    library
        .repos
        .iter()
        .find(|entry| entry.name.eq_ignore_ascii_case(repo))
        .or_else(|| library.repos.iter().find(|entry| entry.path == by_path))
        .map(|entry| entry.path.to_string_lossy().into_owned())
        .ok_or_else(|| format!("no repository named {repo}; `dowse repos` lists them"))
}

fn tag(
    repo: &str,
    add: &[String],
    remove: &[String],
    cwd: &Path,
    cx: &mut App,
) -> Result<Vec<Frame>, String> {
    let hub = RepoHub::global(cx);
    let id = resolve(repo, cwd, cx)?;
    let mut tags = hub.read(cx).library_tags(&id);
    tags.retain(|tag| !remove.contains(tag));
    for tag in add {
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    hub.update(cx, |hub, cx| hub.set_tags(&id, tags.clone(), cx))
        .map_err(|error| format!("{error:#}"))?;
    Ok(vec![Frame::Message(if tags.is_empty() {
        format!("{repo} has no tags")
    } else {
        format!("{repo} is tagged {}", tags.join(" "))
    })])
}

fn index(
    scope: &ScopeSpec,
    wait: bool,
    job: IndexJob,
    cwd: &Path,
    reply: Sender<Frame>,
    cx: &mut App,
) {
    let repos = match select(scope, cwd, cx) {
        Ok(repos) => repos,
        Err(error) => {
            reply.send_blocking(Frame::Error(error)).ok();
            return;
        }
    };
    Remote::lease(&repos, cx);
    let ids: Vec<String> = repos.iter().map(|repo| repo.id.clone()).collect();
    cx.spawn(async move |cx| {
        wait_until_loaded(&ids, cx).await;
        cx.update(|cx| {
            RepoHub::global(cx).update(cx, |hub, cx| {
                for id in &ids {
                    hub.queue_index(id, job, cx);
                }
            })
        });
        let names = cx.update(|cx| {
            let hub = RepoHub::global(cx);
            let hub = hub.read(cx);
            ids.iter()
                .map(|id| hub.library_name(id).unwrap_or_else(|| id.clone()))
                .collect::<Vec<_>>()
        });
        reply
            .send(Frame::Message(format!(
                "{} {}",
                match job {
                    IndexJob::Update => "updating",
                    IndexJob::Rebuild => "rebuilding",
                },
                names.join(", ")
            )))
            .await
            .ok();
        let mut pending = ids.clone();
        while wait && !pending.is_empty() {
            cx.timer(WAIT_STEP * 8).await;
            let finished = cx.update(|cx| {
                let hub = RepoHub::global(cx);
                let hub = hub.read(cx);
                let mut finished = Vec::new();
                pending.retain(|id| {
                    let Some(view) = hub.view(id) else {
                        return false;
                    };
                    if view.is_busy() {
                        return true;
                    }
                    finished.push(format!("{}: {}", view.info.name, view.index_summary()));
                    false
                });
                finished
            });
            for line in finished {
                if reply.send(Frame::Message(line)).await.is_err() {
                    return;
                }
            }
        }
        reply.send(Frame::Done).await.ok();
    })
    .detach();
}

// ----- clones, pulls and tasks ----------------------------------------------------

struct CloneRequest {
    repos: Vec<String>,
    root: Option<std::path::PathBuf>,
    mode: CloneMode,
    tags: Vec<String>,
    pull_every: Option<Interval>,
}

/// Queue clones into `<root>/<owner>/<name>`. Folders already cloned join
/// the library at once.
fn clone(request: CloneRequest, wait: bool, reply: Sender<Frame>, cx: &mut App) {
    let defaults = Windows::clone_defaults(cx);
    let Some(root) = request.root.clone().or(defaults.root.clone()) else {
        reply
            .send_blocking(Frame::Error(
                "say where to clone with --into <folder>; later clones default to it".into(),
            ))
            .ok();
        return;
    };
    Windows::set_clone_defaults(
        CloneDefaults {
            root: Some(root.clone()),
            mode: request.mode,
            owner: defaults.owner,
        },
        cx,
    );
    let hub = RepoHub::global(cx);
    let mut jobs = Vec::new();
    let mut present = Vec::new();
    for full_name in &request.repos {
        let owner = full_name.split('/').next().unwrap_or_default();
        let destination = github::clone_destination(&root, full_name);
        let mut tags = vec![format!("owner:{owner}")];
        tags.extend(request.tags.iter().cloned());
        if destination.join(".git").exists() {
            let adopted = hub.update(cx, |hub, cx| {
                hub.adopt(&destination, &tags, request.pull_every, cx)
            });
            if let Err(error) = adopted {
                reply.send_blocking(Frame::Error(format!("{error:#}"))).ok();
                return;
            }
            present.push(full_name.clone());
            continue;
        }
        jobs.push(CloneJob {
            full_name: full_name.clone(),
            destination,
            mode: request.mode,
            tags,
            pull_every: request.pull_every,
            window: None,
        });
    }
    if !present.is_empty() {
        reply
            .send_blocking(Frame::Message(format!(
                "already cloned, now in the library: {}",
                present.join(", ")
            )))
            .ok();
    }
    let count = jobs.len();
    let ids = TaskHub::global(cx).update(cx, |tasks, cx| tasks.clone_repos(jobs, cx));
    if count > 0 {
        let skipped = count - ids.len();
        reply
            .send_blocking(Frame::Message(format!(
                "cloning {} into {}{}{}",
                dowse_core::app::format::plural(ids.len(), "repository", "repositories"),
                root.display(),
                if skipped > 0 {
                    format!(" ({skipped} already queued)")
                } else {
                    String::new()
                },
                if wait {
                    ""
                } else {
                    "; `dowse tasks` shows how they are doing"
                }
            )))
            .ok();
    }
    finish_tasks(ids, wait, reply, cx);
}

/// Queue pulls of the named repositories, or of those in scope.
fn pull(
    repos: &[String],
    scope: &ScopeSpec,
    wait: bool,
    cwd: &Path,
    reply: Sender<Frame>,
    cx: &mut App,
) {
    let ids: Result<Vec<String>, String> = if repos.is_empty() {
        select(scope, cwd, cx).map(|repos| repos.iter().map(|repo| repo.id.clone()).collect())
    } else {
        repos.iter().map(|repo| resolve(repo, cwd, cx)).collect()
    };
    let ids = match ids {
        Ok(ids) => ids,
        Err(error) => {
            reply.send_blocking(Frame::Error(error)).ok();
            return;
        }
    };
    let (pullable, plain): (Vec<String>, Vec<String>) = ids
        .into_iter()
        .partition(|id| Path::new(id).join(".git").exists());
    if !plain.is_empty() {
        reply
            .send_blocking(Frame::Message(format!(
                "not git repositories, so not pulled: {}",
                plain.join(", ")
            )))
            .ok();
    }
    let tasks = TaskHub::global(cx).update(cx, |tasks, cx| tasks.pull(&pullable, cx));
    reply
        .send_blocking(Frame::Message(format!(
            "pulling {}",
            dowse_core::app::format::plural(pullable.len(), "repository", "repositories")
        )))
        .ok();
    finish_tasks(tasks, wait, reply, cx);
}

/// With `wait`, report each task as it finishes, failing when one did;
/// otherwise answer at once.
fn finish_tasks(ids: Vec<u64>, wait: bool, reply: Sender<Frame>, cx: &mut App) {
    if !wait || ids.is_empty() {
        reply.send_blocking(Frame::Done).ok();
        return;
    }
    cx.spawn(async move |cx| {
        let mut pending = ids;
        let mut failed = 0;
        while !pending.is_empty() {
            cx.timer(WAIT_STEP * 8).await;
            let finished = cx.update(|cx| {
                let infos = TaskHub::global(cx).read(cx).infos();
                let mut finished = Vec::new();
                pending.retain(|id| match infos.iter().find(|info| info.id == *id) {
                    Some(info) if info.state.is_finished() => {
                        finished.push(info.clone());
                        false
                    }
                    Some(_) => true,
                    None => false,
                });
                finished
            });
            for info in finished {
                let line = match &info.state {
                    TaskState::Done { message } => format!("{}: {message}", info.title),
                    TaskState::Failed { error } => {
                        failed += 1;
                        format!("{}: failed: {error}", info.title)
                    }
                    _ => {
                        failed += 1;
                        format!("{}: cancelled", info.title)
                    }
                };
                if reply.send(Frame::Message(line)).await.is_err() {
                    return;
                }
            }
        }
        let last = if failed > 0 {
            Frame::Error(format!(
                "{} did not finish",
                dowse_core::app::format::plural(failed, "task", "tasks")
            ))
        } else {
            Frame::Done
        };
        reply.send(last).await.ok();
    })
    .detach();
}

fn set_pull_every(
    repos: &[String],
    every: Option<Interval>,
    cwd: &Path,
    cx: &mut App,
) -> Result<Vec<Frame>, String> {
    let ids: Vec<String> = repos
        .iter()
        .map(|repo| resolve(repo, cwd, cx))
        .collect::<Result<_, _>>()?;
    if let Some(plain) = ids.iter().find(|id| !Path::new(id).join(".git").exists()) {
        return Err(format!(
            "{plain} is not a git repository, so it cannot be pulled"
        ));
    }
    RepoHub::global(cx)
        .update(cx, |hub, cx| {
            ids.iter()
                .try_for_each(|id| hub.set_pull_every(id, every, cx))
        })
        .map_err(|error| format!("{error:#}"))?;
    Ok(vec![Frame::Message(match every {
        Some(every) => format!(
            "pulling {} every {every} while dowse runs",
            repos.join(", ")
        ),
        None => format!("no longer pulling {}", repos.join(", ")),
    })])
}

fn index_location(
    repos: &[String],
    change: Option<LocationChange>,
    cwd: &Path,
    cx: &mut App,
) -> Result<Vec<Frame>, String> {
    let ids: Vec<String> = repos
        .iter()
        .map(|repo| resolve(repo, cwd, cx))
        .collect::<Result<_, _>>()?;
    let hub = RepoHub::global(cx);
    let mut frames = Vec::new();
    if let Some(change) = change {
        let location = match change {
            LocationChange::Default => None,
            LocationChange::To(location) => Some(location),
        };
        hub.update(cx, |hub, cx| hub.set_index_location(&ids, location, cx))
            .map_err(|error| format!("{error:#}"))?;
        frames.push(Frame::Message(match location {
            Some(location) => format!(
                "keeping the indexes of {} {}",
                repos.join(", "),
                where_(location)
            ),
            None => format!(
                "keeping the indexes of {} where the index.location setting says",
                repos.join(", ")
            ),
        }));
    }
    let hub = hub.read(cx);
    let statuses = ids
        .iter()
        .filter_map(|id| hub.library().get(Path::new(id)))
        .map(|entry| {
            repo_status(
                &hub,
                &RepoInfo {
                    id: entry.path.to_string_lossy().into_owned(),
                    name: entry.name.clone(),
                    root: entry.path.clone(),
                    branch: repo::current_branch(&entry.path),
                    tags: entry.tags.clone(),
                    pull_every: entry.pull_every,
                },
            )
        })
        .collect();
    frames.push(Frame::Repos(statuses));
    Ok(frames)
}

fn where_(location: IndexLocation) -> &'static str {
    match location {
        IndexLocation::Repo => "in their .tgrep",
        IndexLocation::External => "outside the repositories",
    }
}

fn settings(
    set: &[(String, String)],
    unset: &[String],
    cx: &mut App,
) -> Result<Vec<Frame>, String> {
    let hub = RepoHub::global(cx);
    let mut settings = hub.read(cx).settings().clone();
    for (key, value) in set {
        settings.set(key, value)?;
    }
    for key in unset {
        settings.unset(key)?;
    }
    hub.update(cx, |hub, cx| {
        hub.set_index_settings(settings.index.clone(), cx)?;
        hub.set_task_settings(settings.tasks.clone(), cx)?;
        hub.set_update_settings(settings.updates.clone(), cx)
    })
    .map_err(|error| format!("{error:#}"))?;
    TaskHub::global(cx).update(cx, |tasks, cx| tasks.apply_settings(&settings.tasks, cx));
    let values = settings
        .entries()
        .into_iter()
        .map(|(key, value, default)| SettingValue {
            key: key.into(),
            value,
            default,
        })
        .collect();
    Ok(vec![Frame::Settings(values)])
}

/// The tasks, now or once every one has finished.
fn tasks(wait: bool, reply: Sender<Frame>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while wait && cx.update(|cx| TaskHub::keeps_app_running(cx)) {
            cx.timer(WAIT_STEP * 8).await;
            if reply.is_closed() {
                return;
            }
        }
        let infos = cx.update(|cx| TaskHub::global(cx).read(cx).infos());
        reply.send(Frame::Tasks(infos)).await.ok();
        reply.send(Frame::Done).await.ok();
    })
    .detach();
}

fn cancel_tasks(ids: &[u64], all: bool, cx: &mut App) -> Frame {
    let tasks = TaskHub::global(cx);
    let count = tasks.update(cx, |tasks, cx| {
        if all {
            tasks.cancel_all(cx)
        } else {
            ids.iter().filter(|id| tasks.cancel_one(**id, cx)).count()
        }
    });
    Frame::Message(format!(
        "cancelled {}",
        dowse_core::app::format::plural(count, "task", "tasks")
    ))
}

// ----- the app ------------------------------------------------------------------

fn status(cx: &App) -> AppStatus {
    let config = Windows::config(cx);
    let hub = RepoHub::global(cx);
    let hub = hub.read(cx);
    let (started, last_request) =
        cx.global(|remote: &Remote| (remote.started, remote.last_request));
    let windows = Windows::count(cx);
    let quits_in_ms = (windows == 0)
        .then_some(last_request)
        .flatten()
        .map(|last| IDLE_TIMEOUT.saturating_sub(last.elapsed()).as_millis() as u64);
    let (building, queued) = hub.build_queue();
    AppStatus {
        version: dowse_core::app::VERSION.into(),
        pid: std::process::id(),
        uptime_ms: started.elapsed().as_millis() as u64,
        log_file: app_log::log_file(&config.logs_dir()),
        config_dir: config.root().to_path_buf(),
        windows,
        quits_in_ms,
        library_repos: hub.library().repos.len(),
        open_repos: hub.open_count(),
        building,
        queued,
    }
}

fn logs(request: LogsRequest, reply: Sender<Frame>, cx: &mut App) {
    cx.spawn(async move |cx| {
        let buffer = app_log::buffer();
        let mut after = request.after;
        let mut limit = request.limit.max(1);
        loop {
            for entry in buffer.since(after, request.level, limit) {
                after = entry.seq;
                if reply.send(Frame::Log(entry)).await.is_err() {
                    return;
                }
            }
            if !request.follow {
                break;
            }
            limit = usize::MAX;
            cx.timer(FOLLOW_INTERVAL).await;
            if reply.is_closed() {
                return;
            }
        }
        reply.send(Frame::Done).await.ok();
    })
    .detach();
}
