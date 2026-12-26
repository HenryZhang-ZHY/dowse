//! The bar along the bottom: the workspace, and what goes on in the
//! background.

use nsh_core::prelude::*;

use super::Win;
use super::commands::Cmd;
use crate::entity::look;
use crate::state::app::{Dialog, Page};
use crate::state::hub::{IndexActivity, IndexJob, RepoView};
use crate::state::manager::Section;
use crate::state::tasks::TaskHub;
use crate::state::updates::{Install, UpdateHub, progress_text};
use crate::ui::*;
use dowse::app::format;
use dowse::engine::tasks::{TaskKind, TaskState};

/// What the bar says of the repositories.
#[derive(Clone, Debug, Default, PartialEq)]
struct Repositories {
    total: usize,
    in_scope: usize,
    activity: Option<String>,
    failed: usize,
    changed: usize,
}

fn repositories(win: Win) -> Repositories {
    win.look(|app, cx| {
        let repos = app.repo_views(cx);
        let in_scope: Vec<&RepoView> = app.in_scope(&repos).collect();
        let count = |activity: &dyn Fn(&IndexActivity) -> bool| {
            repos.iter().filter(|repo| activity(&repo.activity)).count()
        };
        let queued = count(&|activity| *activity == IndexActivity::Queued);
        let loading = count(&|activity| *activity == IndexActivity::Loading);
        let building = repos
            .iter()
            .find(|repo| repo.activity == IndexActivity::Building);
        let activity = match building {
            Some(repo) if queued > 0 => {
                Some(format!("Indexing {} ({queued} queued)…", repo.info.name))
            }
            Some(repo) => Some(format!("Indexing {}…", repo.info.name)),
            None if loading > 0 => Some(format!(
                "Loading {}…",
                format::plural(loading, "index", "indexes")
            )),
            None => None,
        };
        Repositories {
            total: repos.len(),
            in_scope: in_scope.len(),
            activity,
            failed: count(&|activity| {
                matches!(activity, IndexActivity::Failed(_) | IndexActivity::Missing)
            }),
            changed: in_scope.iter().map(|repo| repo.changed_files).sum(),
        }
    })
}

/// The clones and pulls running, in a few words.
fn tasks() -> Option<String> {
    let infos = look(|cx| TaskHub::global(cx).read(cx).infos());
    let running: Vec<_> = infos
        .iter()
        .filter(|info| info.state == TaskState::Running)
        .collect();
    let queued = infos
        .iter()
        .filter(|info| info.state == TaskState::Queued)
        .count();
    if running.is_empty() && queued == 0 {
        return None;
    }
    let text = match running.as_slice() {
        [one] => {
            let verb = match one.kind {
                TaskKind::Clone => "Cloning",
                TaskKind::Pull => "Pulling",
            };
            format!("{verb} {}", one.title)
        }
        many => format!("{} tasks running", many.len()),
    };
    Some(if queued > 0 {
        format!("{text} · {queued} queued")
    } else {
        text
    })
}

/// What the bar says of an update: available, installing, installed.
#[derive(Clone, Debug, PartialEq)]
struct UpdateNote {
    /// None while it is being installed.
    glyph: Option<Icon>,
    text: String,
    problem: bool,
    tip: &'static str,
}

fn update() -> Option<UpdateNote> {
    look(|cx| {
        let hub = UpdateHub::global(cx);
        let hub = hub.read(cx);
        let (glyph, text, tip) = match hub.install_state() {
            Install::Running(progress) => (
                None,
                format!("Updating dowse… {}", progress_text(progress)),
                "Show the update",
            ),
            Install::Done(version) => (
                Some(Icon::RotateCw),
                format!("Restart to run dowse {version}"),
                "Restart dowse into the new version",
            ),
            Install::Failed(_) => (
                Some(Icon::Download),
                "The update failed".into(),
                "Show what went wrong",
            ),
            Install::Idle => (
                Some(Icon::Download),
                format!("dowse {} is available", hub.offer()?.version),
                "Show the new version",
            ),
        };
        Some(UpdateNote {
            glyph,
            text,
            problem: matches!(hub.install_state(), Install::Failed(_)),
            tip,
        })
    })
}

fn update_note(win: Win, note: UpdateNote) -> impl IntoElement {
    let color = match (&note.glyph, note.problem) {
        (_, true) => theme::danger(),
        (None, _) => theme::muted(),
        _ => theme::link(),
    };
    row()
        .flex_none()
        .gap_1()
        .child(match note.glyph {
            Some(glyph) => icon(glyph, 12.).tint_color(color),
            None => spinner(12.),
        })
        .child(
            action(note.text, color, move || {
                win.act(|app, cx| app.show_dialog(Dialog::Updates, cx))
            })
            .tooltip(tip(note.tip)),
        )
}

pub fn bar(win: Win) -> impl IntoElement {
    let repos = computed(move || repositories(win));
    let tasks = computed(tasks);
    row()
        .flex_none()
        .gap_3()
        .px_3()
        .h(px(30.))
        .border_t_1()
        .border_color(theme::border())
        .bg(theme::sidebar())
        .child(
            row()
                .flex_none()
                .gap_1()
                .child(icon(Icon::Layers, 12.).tint_color(theme::muted()))
                .child(note(move || win.get(|app| app.workspace_name()))),
        )
        .child(note(move || {
            repos.with(|repos| match repos.total {
                0 => "No repositories yet".to_string(),
                total => format!(
                    "{} · {} in scope",
                    format::plural(total, "repository", "repositories"),
                    repos.in_scope
                ),
            })
        }))
        .child(view().flex_1())
        .child(region(update, move |note| {
            note.map(|note| update_note(win, note))
        }))
        .child(when(
            move || tasks.with(Option::is_some),
            move || {
                row()
                    .gap_1()
                    .child(spinner(12.))
                    .child(
                        action(
                            move || tasks.get().unwrap_or_default(),
                            theme::muted(),
                            move || win.act(|app, cx| app.open_section(Section::Tasks, cx)),
                        )
                        .tooltip(tip("Show the background tasks")),
                    )
            },
        ))
        .child(when(
            move || repos.with(|repos| repos.activity.is_some()),
            move || {
                row().gap_1().child(spinner(12.)).child(note(move || {
                    repos.with(|repos| repos.activity.clone().unwrap_or_default())
                }))
            },
        ))
        .child(when(
            move || repos.with(|repos| repos.failed > 0),
            move || {
                action(
                    move || {
                        let failed = repos.with(|repos| repos.failed);
                        format!(
                            "{} need attention",
                            format::plural(failed, "repository", "repositories")
                        )
                    },
                    theme::danger(),
                    move || win.act(|app, cx| app.show_page(Page::Repositories, cx)),
                )
            },
        ))
        .child(when(
            move || repos.with(|repos| repos.changed > 0),
            move || {
                view()
                    .child(note(move || {
                        let changed = repos.with(|repos| repos.changed);
                        format!(
                            "{} changed since indexing",
                            format::plural(changed, "file", "files")
                        )
                    }))
                    .tooltip(tip("Files changed since their repository was indexed. Searches read them directly, so results stay current."))
            },
        ))
        .child(when(
            move || repos.with(|repos| repos.total > 0),
            move || {
                text_button(
                    Kind::Ghost,
                    Scale::Small,
                    Some(Icon::RefreshCw),
                    "Update indexes",
                    move || win.act(|app, cx| app.queue_scope_indexes(IndexJob::Update, cx)),
                )
                .disabled(move || repos.with(|repos| repos.in_scope == 0))
                .tooltip(tip(Cmd::UpdateIndex.tip(
                    "Bring the indexes in scope up to date, reading only the files that changed",
                )))
            },
        ))
}

/// Words in the bar that do something.
fn action(
    label: impl IntoReactive<SharedString>,
    color: AdaptiveColor,
    on_press: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    nsh_base::button()
        .flex_none()
        .rounded(px(3.))
        .on_press(on_press)
        .focus_visible(|s| s.outline(px(2.)).outline_color(theme::ring()))
        .hover(|s| s.opacity(0.7))
        .child(text(label).text_xs().text_color(color))
}
