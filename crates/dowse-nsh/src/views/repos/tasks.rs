//! The background tasks: the clones and pulls running, waiting and done.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use nsh_core::prelude::*;

use crate::entity::{Context, act, look};
use crate::state::tasks::TaskHub;
use crate::ui::*;
use crate::views::Win;
use dowse::app::format;
use dowse::engine::tasks::{MAX_LIMIT, TaskInfo, TaskKind, TaskState};

fn change<R>(f: impl FnOnce(&mut TaskHub, &mut Context<TaskHub>) -> R) -> R {
    act(|cx| TaskHub::global(cx).update(cx, f))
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

pub fn section(win: Win) -> impl IntoElement {
    let infos = computed(|| ordered(look(|cx| TaskHub::global(cx).read(cx).infos())));
    let counts = computed(move || infos.with(|infos| Counts::of(infos)));
    let toolbar = row()
        .flex_none()
        .px_6()
        .pt_4()
        .pb_3()
        .gap_4()
        .child(
            line(move || {
                let Counts {
                    running,
                    queued,
                    finished,
                } = counts.get();
                format!("{running} running · {queued} queued · {finished} finished")
            })
            .text_sm(),
        )
        .child(view().flex_1())
        .child(stepper(win, "Clones at once", TaskKind::Clone))
        .child(stepper(win, "Pulls at once", TaskKind::Pull))
        .child(
            text_button(
                Kind::Ghost,
                Scale::Small,
                Some(Icon::CircleStop),
                "Cancel All",
                || {
                    change(TaskHub::cancel_all);
                },
            )
            .disabled(move || counts.with(|counts| counts.running + counts.queued == 0)),
        )
        .child(
            text_button(
                Kind::Ghost,
                Scale::Small,
                Some(Icon::ListX),
                "Clear Finished",
                || change(TaskHub::clear_finished),
            )
            .disabled(move || counts.with(|counts| counts.finished == 0)),
        );
    view().flex_1().min_h_0().child(toolbar).child(region(
        move || infos.with(Vec::is_empty),
        move |empty| {
            if empty {
                empty_state(
                    Icon::ListChecks,
                    theme::muted(),
                    "No tasks",
                    "Clones and pulls run here in the background, so you can keep searching.",
                )
                .into_element()
            } else {
                scrolling(
                    view()
                        .mx_6()
                        .mb_6()
                        .border_1()
                        .border_color(theme::border())
                        .rounded(theme::RADIUS_LARGE)
                        .overflow_hidden()
                        .child(each(
                            move || infos.get(),
                            |info: &TaskInfo| info.id,
                            move |info, at| region(move || info.get(), move |info| task(info, at)),
                        )),
                )
                .into_element()
            }
        },
    ))
}

/// How many of `kind` run at once, to change.
fn stepper(win: Win, label: &'static str, kind: TaskKind) -> impl IntoElement {
    let limit = computed(move || look(|cx| TaskHub::global(cx).read(cx).limit(kind)));
    let set = move |limit: usize| {
        if let Err(error) = act(|cx| TaskHub::change_limit(kind, limit, cx)) {
            win.act(|app, cx| app.notify_error(error, cx));
        }
    };
    row()
        .flex_none()
        .gap_1()
        .child(note(label))
        .child(
            icon_button(
                Icon::Minus,
                Scale::Small,
                format!("{label}: fewer"),
                move || set(limit.get_untracked().saturating_sub(1)),
            )
            .disabled(move || limit.get() <= 1),
        )
        .child(
            text(move || limit.get().to_string())
                .w(px(20.))
                .text_center()
                .text_sm(),
        )
        .child(
            icon_button(
                Icon::Plus,
                Scale::Small,
                format!("{label}: more"),
                move || set(limit.get_untracked() + 1),
            )
            .disabled(move || limit.get() >= MAX_LIMIT),
        )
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

fn state(info: &TaskInfo) -> (String, AdaptiveColor) {
    match &info.state {
        TaskState::Queued => ("Queued".into(), theme::muted()),
        TaskState::Running => (
            info.fraction
                .map(|fraction| format!("{:.0}%", fraction * 100.0))
                .unwrap_or_else(|| "Running".into()),
            theme::foreground(),
        ),
        TaskState::Done { message } => (message.clone(), theme::success()),
        TaskState::Failed { error } => (error.clone(), theme::danger()),
        TaskState::Cancelled => ("Cancelled".into(), theme::muted()),
    }
}

fn task(info: TaskInfo, at: ReadSignal<usize>) -> impl IntoElement {
    let id = info.id;
    let (glyph, kind) = match info.kind {
        TaskKind::Clone => (Icon::Download, "Clone"),
        TaskKind::Pull => (Icon::CloudDownload, "Pull"),
    };
    let (said, color) = state(&info);
    let when = format::ago(
        SystemTime::UNIX_EPOCH + Duration::from_secs(info.finished_at.unwrap_or(info.queued_at)),
        SystemTime::now(),
    );
    let fraction = info.fraction;
    let progress = (info.state == TaskState::Running).then(|| {
        row()
            .gap_2()
            .child(
                view()
                    .w(px(240.))
                    .flex_none()
                    .child(meter("Progress", move || fraction)),
            )
            .child(
                line(info.detail.clone())
                    .text_xs()
                    .text_color(theme::muted()),
            )
    });
    let retryable = matches!(info.state, TaskState::Failed { .. } | TaskState::Cancelled);
    let actions = row()
        .flex_none()
        .w(px(56.))
        .justify_end()
        .gap(px(2.))
        .children((!info.state.is_finished()).then(|| {
            icon_button(Icon::Close, Scale::Small, "Cancel", move || {
                change(|tasks, cx| tasks.cancel(id, cx))
            })
        }))
        .children(retryable.then(|| {
            icon_button(Icon::RotateCw, Scale::Small, "Try again", move || {
                change(|tasks, cx| tasks.retry(id, cx))
            })
        }))
        .children(
            folder(&info)
                .filter(|folder| folder.exists())
                .map(|folder| {
                    icon_button(
                        Icon::FolderOpen,
                        Scale::Small,
                        "Show in file manager",
                        move || crate::system::reveal(folder.clone()),
                    )
                }),
        );
    row()
        .gap_3()
        .px_3()
        .py_2()
        .border_color(theme::border())
        .style_when(move || at.get() > 0, |s| s.border_t_1())
        .child(icon(glyph, 16.).tint_color(theme::muted()))
        .child(
            view()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    row()
                        .gap_2()
                        .child(note(kind).flex_none())
                        .child(line(info.title.clone()).font_weight(FontWeight::SEMIBOLD)),
                )
                .children(progress),
        )
        .child(
            line(said.clone())
                .max_w(px(420.))
                .text_xs()
                .text_color(color)
                .tooltip(tip(said)),
        )
        .child(note(when).w(px(80.)).flex_none().text_right())
        .child(actions)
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
