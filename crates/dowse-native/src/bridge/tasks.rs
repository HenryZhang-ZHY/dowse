//! The background tasks: the clones and pulls running, waiting and done.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use nsh_core::prelude::*;

use super::ask;
use crate::entity::{Context, act, look};
use crate::state::tasks::TaskHub;
use dowse_core::app::format;
use dowse_core::engine::tasks::{MAX_LIMIT, TaskInfo, TaskKind, TaskState};

/// The background tasks, which every window shares.
#[module]
pub struct Tasks;

/// What a task does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PropEnum)]
pub enum Kind {
    Clone,
    Pull,
}

impl From<Kind> for TaskKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Clone => Self::Clone,
            Kind::Pull => Self::Pull,
        }
    }
}

/// How what a task says is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PropEnum)]
pub enum Tone {
    Muted,
    Plain,
    Success,
    Danger,
}

/// A task.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct TaskLook {
    pub id: u32,
    pub kind: Kind,
    pub title: String,
    pub said: String,
    pub tone: Tone,
    pub when: String,
    pub running: bool,
    pub fraction: Option<f32>,
    pub detail: String,
    pub can_cancel: bool,
    pub can_retry: bool,
    /// The folder it made or works in, if that is there.
    pub folder: Option<String>,
}

/// How many tasks of a kind run at once.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct Limit {
    pub count: u32,
    pub fewer: bool,
    pub more: bool,
}

/// The background tasks.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct TasksLook {
    /// Running first, then queued in turn, then the latest finished.
    pub rows: Vec<TaskLook>,
    pub counts: String,
    /// Some run or wait.
    pub active: bool,
    pub finished: bool,
    pub clones: Limit,
    pub pulls: Limit,
}

#[module]
impl Tasks {
    /// The background tasks.
    pub fn look(_cx: &mut ModuleCx) -> Memo<TasksLook> {
        super::kept(tasks)
    }

    /// Lets one more task of `kind` run at once, or one fewer.
    pub fn change_limit(window: u32, kind: Kind, more: bool, _cx: &mut ModuleCx) {
        let kind = kind.into();
        let changed = act(|cx| {
            let limit = TaskHub::global(cx).read(cx).limit(kind);
            let limit = if more { limit + 1 } else { limit - 1 };
            TaskHub::change_limit(kind, limit, cx)
        });
        if let Err(error) = changed {
            ask(window, |app, cx| app.notify_error(error, cx));
        }
    }

    /// Stops the task.
    pub fn cancel(id: u32, _cx: &mut ModuleCx) {
        change(|tasks, cx| tasks.cancel(id.into(), cx));
    }

    /// Runs the task again.
    pub fn retry(id: u32, _cx: &mut ModuleCx) {
        change(|tasks, cx| tasks.retry(id.into(), cx));
    }
}

fn change(f: impl FnOnce(&mut TaskHub, &mut Context<TaskHub>)) {
    act(|cx| TaskHub::global(cx).update(cx, f));
}

/// How many tasks there are of each sort.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Counts {
    running: usize,
    queued: usize,
    finished: usize,
}

impl Counts {
    fn of(infos: &[TaskInfo]) -> Self {
        let mut counts = Self::default();
        for info in infos {
            *match info.state {
                TaskState::Running => &mut counts.running,
                TaskState::Queued => &mut counts.queued,
                _ => &mut counts.finished,
            } += 1;
        }
        counts
    }
}

/// Running first, then queued in turn, then the latest finished.
fn ordered(mut infos: Vec<TaskInfo>) -> Vec<TaskInfo> {
    infos.sort_by_key(|info| {
        let id = info.id as i64;
        match info.state {
            TaskState::Running => (0, -id),
            TaskState::Queued => (1, id),
            _ => (2, -id),
        }
    });
    infos
}

fn tasks() -> TasksLook {
    look(|cx| {
        let hub = TaskHub::global(cx);
        let hub = hub.read(cx);
        let infos = ordered(hub.infos());
        let Counts {
            running,
            queued,
            finished,
        } = Counts::of(&infos);
        let limit = |kind| {
            let count = hub.limit(kind);
            Limit {
                count: count as u32,
                fewer: count > 1,
                more: count < MAX_LIMIT,
            }
        };
        TasksLook {
            rows: infos.iter().map(task).collect(),
            counts: format!("{running} running · {queued} queued · {finished} finished"),
            active: running + queued > 0,
            finished: finished > 0,
            clones: limit(TaskKind::Clone),
            pulls: limit(TaskKind::Pull),
        }
    })
}

/// The folder a task made or works in.
fn folder(info: &TaskInfo) -> Option<PathBuf> {
    match (&info.kind, &info.state) {
        (TaskKind::Clone, TaskState::Done { message }) => {
            message.strip_prefix("cloned into ").map(PathBuf::from)
        }
        (TaskKind::Pull, _) => Some(PathBuf::from(&info.key)),
        _ => None,
    }
}

fn said(info: &TaskInfo) -> (String, Tone) {
    match &info.state {
        TaskState::Queued => ("Queued".into(), Tone::Muted),
        TaskState::Running => (
            info.fraction
                .map(|fraction| format!("{:.0}%", fraction * 100.0))
                .unwrap_or_else(|| "Running".into()),
            Tone::Plain,
        ),
        TaskState::Done { message } => (message.clone(), Tone::Success),
        TaskState::Failed { error } => (error.clone(), Tone::Danger),
        TaskState::Cancelled => ("Cancelled".into(), Tone::Muted),
    }
}

fn task(info: &TaskInfo) -> TaskLook {
    let (said, tone) = said(info);
    let at = Duration::from_secs(info.finished_at.unwrap_or(info.queued_at));
    TaskLook {
        id: info.id as u32,
        kind: match info.kind {
            TaskKind::Clone => Kind::Clone,
            TaskKind::Pull => Kind::Pull,
        },
        title: info.title.clone(),
        said,
        tone,
        when: format::ago(SystemTime::UNIX_EPOCH + at, SystemTime::now()),
        running: info.state == TaskState::Running,
        fraction: info.fraction,
        detail: info.detail.clone(),
        can_cancel: !info.state.is_finished(),
        can_retry: matches!(info.state, TaskState::Failed { .. } | TaskState::Cancelled),
        folder: folder(info)
            .filter(|folder| folder.exists())
            .map(|folder| folder.to_string_lossy().into_owned()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn info(id: u64, state: TaskState) -> TaskInfo {
        TaskInfo {
            id,
            kind: TaskKind::Clone,
            key: format!("owner/{id}"),
            title: format!("owner/{id}"),
            state,
            fraction: None,
            detail: String::new(),
            queued_at: 0,
            finished_at: None,
        }
    }

    fn done() -> TaskState {
        TaskState::Done {
            message: "cloned into C:/code/owner/name".into(),
        }
    }

    #[test]
    fn running_tasks_come_first_then_the_queue_in_turn_then_the_latest_finished() {
        let infos = vec![
            info(1, done()),
            info(2, TaskState::Cancelled),
            info(3, TaskState::Queued),
            info(4, TaskState::Running),
            info(5, TaskState::Queued),
        ];
        let ids: Vec<u64> = ordered(infos).iter().map(|info| info.id).collect();
        assert_eq!(ids, [4, 3, 5, 2, 1]);
    }

    #[test]
    fn a_failed_or_cancelled_task_counts_as_finished() {
        let failed = TaskState::Failed {
            error: "offline".into(),
        };
        let infos = [
            info(1, failed),
            info(2, TaskState::Cancelled),
            info(3, TaskState::Running),
            info(4, TaskState::Queued),
        ];
        assert_eq!(
            Counts::of(&infos),
            Counts {
                running: 1,
                queued: 1,
                finished: 2
            }
        );
    }

    #[test]
    fn a_finished_clone_knows_its_folder_and_a_running_one_has_none_yet() {
        assert_eq!(
            folder(&info(1, done())),
            Some(PathBuf::from("C:/code/owner/name"))
        );
        assert_eq!(folder(&info(1, TaskState::Running)), None);
    }
}
