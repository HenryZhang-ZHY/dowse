//! An owner's repositories on GitHub, to clone.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use nsh_core::prelude::*;

use super::ui::*;
use super::{Win, WindowProps, of_window};
use crate::bridge::repositories::chosen;
use crate::state::app::SearchApp;
use crate::state::manager::RemoteStatus;
use dowse_core::app::format;
use dowse_core::engine::github::{self, RemoteRepo};
use dowse_core::engine::repo;

/// The header holds what can be done to the rows selected, so choosing one
/// moves nothing.
const HEADER_HEIGHT: f32 = 40.;
const ROW_HEIGHT: f32 = 56.;
const LANGUAGE_WIDTH: f32 = 110.;
const SIZE_WIDTH: f32 = 70.;
const PUSHED_WIDTH: f32 = 80.;
const STATUS_WIDTH: f32 = 150.;

/// The GitHub repositories listed, to select for cloning.
#[component]
pub fn RemoteRepositories(props: WindowProps) -> impl IntoElement {
    of_window(props.window, |win| table(win, Local::new(win)))
}

/// What every row is compared with to say where its repository stands.
#[derive(Clone, Copy)]
struct Local {
    statuses: Memo<HashMap<String, RemoteStatus>>,
    root: Memo<Option<PathBuf>>,
}

impl Local {
    fn new(win: Win) -> Self {
        Self {
            statuses: computed(move || win.get(SearchApp::remote_statuses)),
            root: computed(move || win.get(SearchApp::destination_root)),
        }
    }

    /// Where `repo` stands on this machine, in a binding.
    fn status(self, app: SearchApp, repo: &RemoteRepo) -> RemoteStatus {
        self.statuses.with(|statuses| {
            self.root
                .with(|root| app.remote_status(repo, statuses, root.as_ref()))
        })
    }
}

fn clonable(status: &RemoteStatus) -> bool {
    matches!(status, RemoteStatus::Available | RemoteStatus::Failed(_))
}

fn table(win: Win, local: Local) -> impl IntoElement {
    let area = element_ref();
    view()
        .flex_1()
        .min_h_0()
        .mx_6()
        .border_1()
        .border_color(theme::border())
        .rounded(theme::RADIUS_LARGE)
        .overflow_hidden()
        .child(header(win, local))
        .child(
            view()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    list(
                        move || win.get(|app| app.manager.github.visible.with(Vec::len)),
                        move |at| {
                            region(
                                move || {
                                    let index = at.index();
                                    win.get(|app| {
                                        let github = app.manager.github;
                                        let repo =
                                            github.visible.with(|kept| kept.get(index).copied())?;
                                        github.listing.with(|all| all.repos.get(repo).cloned())
                                    })
                                },
                                move |repo| repo.map(|repo| remote(win, local, repo)),
                            )
                        },
                    )
                    .estimated_item_size(px(ROW_HEIGHT))
                    .element_ref(&area)
                    .scrollbar(false)
                    .flex_1(),
                )
                .child(bar(area)),
        )
}

/// The top of the table: a box that selects every repository shown that can
/// be cloned, and the column names.
fn header(win: Win, local: Local) -> impl IntoElement {
    let selected = computed(move || win.get(|app| app.manager.github.selected.with(BTreeSet::len)));
    let state = computed(move || {
        win.get(|app| {
            let github = app.manager.github;
            let (listing, visible) = (github.listing.get(), github.visible.get());
            let selected = github.selected.get();
            let shown = || visible.iter().filter_map(|index| listing.repos.get(*index));
            let picked = shown()
                .filter(|repo| selected.contains(&repo.full_name))
                .count();
            // Only with something selected: every row shown is then asked
            // whether it can be cloned, which the disk answers once.
            if picked == 0 {
                return Tick::Off;
            }
            let all = shown()
                .filter(|repo| clonable(&local.status(app, repo)))
                .count();
            chosen(picked, all)
        })
    });
    row()
        .flex_none()
        .h(px(HEADER_HEIGHT))
        .px_3()
        .gap_3()
        .border_b_1()
        .border_color(theme::border())
        .bg(theme::secondary())
        .style_when(move || selected.get() > 0, |s| s.bg(theme::accent()))
        .child(tick_box(
            move || {
                if state.get() == Tick::On {
                    "Clear the selection"
                } else {
                    "Select every repository shown that is not cloned yet"
                }
            },
            None,
            move || state.get(),
            Reactive::Static(false),
            move || {
                let select = state.get_untracked() != Tick::On;
                win.act(|app| app.select_all_remote(select))
            },
        ))
        .child(region(
            move || selected.get() > 0,
            move |selecting| {
                if selecting {
                    row()
                        .flex_1()
                        .gap_3()
                        .child(
                            text(move || format!("{} selected", selected.get()))
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(note("Choose where and how below, then Clone").flex_1())
                        .child(text_button(Some(Icon::Close), "Clear", move || {
                            win.act(|app| app.select_all_remote(false))
                        }))
                } else {
                    row()
                        .flex_1()
                        .gap_3()
                        .child(note("Repository").flex_1())
                        .child(cell(LANGUAGE_WIDTH, "Language"))
                        .child(cell(SIZE_WIDTH, "Size").text_right())
                        .child(cell(PUSHED_WIDTH, "Pushed").text_right())
                        .child(view().w(px(STATUS_WIDTH)).flex_none())
                }
            },
        ))
}

fn cell(width: f32, words: impl IntoReactive<SharedString>) -> Text {
    note(words).w(px(width)).flex_none().number_of_lines(1)
}

/// The folder of a clone this workspace lacks, such as one made from the
/// command line or another window, which can join it.
fn joinable(app: SearchApp, root: Option<&PathBuf>, full_name: &str) -> Option<PathBuf> {
    let folder = github::clone_destination(root?, full_name);
    let id = repo::identity(&folder).to_string_lossy().into_owned();
    (!app.members.with(|members| members.contains(&id))).then_some(folder)
}

/// A GitHub repository in the clone list.
fn remote(win: Win, local: Local, repo: RemoteRepo) -> impl IntoElement {
    let name = Rc::new(repo.full_name.clone());
    let repo = Rc::new(repo);
    let status = {
        let repo = repo.clone();
        computed(move || win.get(|app| local.status(app, &repo)))
    };
    let selected = {
        let name = name.clone();
        computed(move || {
            win.get(|app| {
                app.manager
                    .github
                    .selected
                    .with(|selected| selected.contains(&*name))
            })
        })
    };
    let joins = {
        let name = name.clone();
        computed(move || {
            if status.get() != RemoteStatus::Cloned {
                return None;
            }
            let root = local.root.get();
            win.get(|app| joinable(app, root.as_ref(), &name))
        })
    };
    let selectable = move || status.with(clonable);
    let (pressed, ticked) = (name.clone(), name.clone());
    let pushed = repo
        .pushed_at
        .as_deref()
        .and_then(github::parse_timestamp)
        .map(|at| format::ago(at, SystemTime::now()))
        .unwrap_or_default();
    let description = if repo.description.is_empty() {
        "No description".to_string()
    } else {
        repo.description.clone()
    };
    row()
        .w_full()
        .h(px(ROW_HEIGHT))
        .gap_3()
        .px_3()
        .border_b_1()
        .border_color(theme::border())
        .hover(|s| s.bg(theme::secondary()))
        .style_when(move || selected.get(), |s| s.bg(theme::accent()))
        .on_press(move || {
            if untracked(selectable) {
                win.act(|app| app.toggle_remote(&pressed))
            }
        })
        .child(tick_box(
            format!("Select {name}"),
            None,
            move || {
                if selected.get() || status.with(|status| *status == RemoteStatus::Cloned) {
                    Tick::On
                } else {
                    Tick::Off
                }
            },
            IntoReactive::into_reactive(move || !selectable()),
            move || win.act(|app| app.toggle_remote(&ticked)),
        ))
        .child(
            view()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    row()
                        .gap_2()
                        .child(
                            row()
                                .min_w_0()
                                .child(
                                    text(format!("{}/", repo.owner))
                                        .flex_none()
                                        .text_sm()
                                        .text_color(theme::muted()),
                                )
                                .child(
                                    line(repo.name.clone())
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD),
                                ),
                        )
                        .children(
                            repo.private
                                .then(|| chip(Some(Icon::Lock), "private", None)),
                        )
                        .children(repo.fork.then(|| chip(Some(Icon::GitFork), "fork", None)))
                        .children(repo.archived.then(|| {
                            chip(Some(Icon::Archive), "archived", Some(theme::warning()))
                        })),
                )
                .child(line(description).text_xs().text_color(theme::muted())),
        )
        .child(cell(
            LANGUAGE_WIDTH,
            repo.language.clone().unwrap_or_default(),
        ))
        .child(cell(SIZE_WIDTH, format::kilobytes(repo.size_kb)).text_right())
        .child(cell(PUSHED_WIDTH, pushed).text_right())
        .child(
            row()
                .w(px(STATUS_WIDTH))
                .flex_none()
                .justify_end()
                .child(region(
                    move || (status.get(), joins.get()),
                    move |(status, joins)| standing(win, status, joins),
                )),
        )
}

fn standing(win: Win, status: RemoteStatus, joins: Option<PathBuf>) -> Option<AnyElement> {
    Some(match status {
        RemoteStatus::Available => return None,
        RemoteStatus::Cloned => match joins {
            Some(folder) => text_button(Some(Icon::Plus), "Add to Workspace", move || {
                win.act(|app| app.add_repositories(vec![folder.clone()]))
            })
            .tooltip(tip("Cloned already; add it to this workspace"))
            .into_element(),
            None => row()
                .gap_1()
                .child(icon(Icon::Check, 12.).tint_color(theme::success()))
                .child(note("Cloned").text_color(theme::success()))
                .into_element(),
        },
        RemoteStatus::Queued => note("Queued").into_element(),
        RemoteStatus::Cloning(fraction) => row()
            .gap(px(6.))
            .child(view().w(px(70.)).child(meter("Cloning", move || fraction)))
            .child(note(format!("{:.0}%", fraction.unwrap_or(0.0) * 100.0)))
            .into_element(),
        RemoteStatus::Failed(error) => note("Failed")
            .text_color(theme::danger())
            .tooltip(tip(error))
            .into_element(),
    })
}
