//! The workspace's repositories, to filter, select and act on.

use std::path::Path;
use std::rc::Rc;
use std::time::SystemTime;

use nsh_core::prelude::*;

use super::{HEADER_HEIGHT, chosen, interval_entries, location_entries, location_label};
use crate::entity::{Context, look};
use crate::state::app::SearchApp;
use crate::state::hub::{IndexActivity, IndexJob, RepoView};
use crate::state::manager::Section;
use crate::state::tasks::{PullRecord, TaskHub};
use crate::ui::*;
use crate::views::Win;
use crate::views::scope::tag_label;
use dowse::app::format;
use dowse::engine::index::display_path;
use dowse::engine::settings::IndexLocation;
use dowse::engine::sync::Interval;

const STATUS_WIDTH: f32 = 320.;
/// Three buttons and the one that opens a row.
const ACTIONS_WIDTH: f32 = 102.;
const LABEL_WIDTH: f32 = 110.;

/// The repositories the filter keeps.
type Shown = Memo<Vec<RepoView>>;

/// What the place below the toolbar shows.
#[derive(Clone, Copy, PartialEq)]
enum Body {
    NoRepositories,
    NoMatch,
    Rows,
}

pub fn section(win: Win) -> impl IntoElement {
    let shown: Shown = computed(move || win.look(|app, cx| app.managed_repos(cx)));
    view()
        .flex_1()
        .min_h_0()
        .child(toolbar(win, shown))
        .child(region(
            move || {
                if win.get(|app| app.members.is_empty()) {
                    Body::NoRepositories
                } else if shown.with(Vec::is_empty) {
                    Body::NoMatch
                } else {
                    Body::Rows
                }
            },
            move |body| match body {
                Body::NoRepositories => nothing_yet(win).into_element(),
                Body::NoMatch => view()
                    .child(header(win, shown))
                    .child(
                        view()
                            .mx_6()
                            .border_l_1()
                            .border_r_1()
                            .border_b_1()
                            .border_color(theme::border())
                            .rounded_b(theme::RADIUS_LARGE)
                            .child(empty_state(
                                Icon::Search,
                                theme::muted(),
                                "No repositories match the filter",
                                "",
                            )),
                    )
                    .into_element(),
                Body::Rows => view()
                    .flex_1()
                    .min_h_0()
                    .child(header(win, shown))
                    .child(rows(win, shown))
                    .into_element(),
            },
        ))
}

fn ids(shown: Shown) -> Vec<String> {
    shown.with_untracked(|repos| repos.iter().map(|repo| repo.info.id.clone()).collect())
}

fn toolbar(win: Win, shown: Shown) -> impl IntoElement {
    let filter = win.get(|app| app.manager.filter.clone());
    let nothing = move || shown.with(Vec::is_empty);
    row()
        .flex_none()
        .px_6()
        .pt_4()
        .pb_3()
        .gap_3()
        .child(
            view().w(px(420.)).child(
                field(&filter, "Filter by name, path, branch or tag")
                    .icon(Icon::Search)
                    .clearable(),
            ),
        )
        .child(
            note(move || {
                let total = win.get(|app| app.members.len());
                match shown.with(Vec::len) {
                    shown if shown == total => format::plural(total, "repository", "repositories"),
                    shown => format!("{shown} of {total} shown"),
                }
            })
            .flex_none(),
        )
        .child(view().flex_1())
        .child(
            text_button(
                Kind::Ghost,
                Scale::Small,
                Some(Icon::CloudDownload),
                "Pull all",
                move || win.act(|app, cx| app.pull_repos(ids(shown), cx)),
            )
            .disabled(nothing)
            .tooltip(tip(
                "Pull every repository shown: fetch, and fast-forward when that is safe",
            )),
        )
        .child(
            text_button(
                Kind::Ghost,
                Scale::Small,
                Some(Icon::RefreshCw),
                "Update indexes",
                move || win.act(|app, cx| app.index_repos(&ids(shown), IndexJob::Update, cx)),
            )
            .disabled(nothing)
            .tooltip(tip(
                "Update the index of every repository shown, reading only the files that changed",
            )),
        )
}

fn nothing_yet(win: Win) -> impl IntoElement {
    empty_state(
        Icon::FolderGit2,
        theme::muted(),
        "No repositories in this workspace yet",
        "Add folders from disk, or clone repositories from GitHub.",
    )
    .child(
        row()
            .gap_2()
            .pt_2()
            .child(text_button(
                Kind::Outline,
                Scale::Medium,
                Some(Icon::FolderOpen),
                "Add Folders…",
                move || win.act(|app, cx| app.prompt_for_repositories(cx)),
            ))
            .child(text_button(
                Kind::Primary,
                Scale::Medium,
                Some(Icon::Github),
                "Clone from GitHub…",
                move || win.act(|app, cx| app.show_section(Section::GitHub, cx)),
            )),
    )
}

// ----- the header --------------------------------------------------------------

/// The top of the table: a box that selects every repository shown, and the
/// column names, or with some selected, what can be done to them.
fn header(win: Win, shown: Shown) -> impl IntoElement {
    let selecting = computed(move || !win.get(|app| app.selected_ids().is_empty()));
    let state = computed(move || {
        shown.with(|repos| {
            let selected = win.get(|app| {
                let selected = &app.manager.selected;
                let ids = repos.iter().map(|repo| &repo.info.id);
                ids.filter(|id| selected.contains(*id)).count()
            });
            chosen(selected, repos.len())
        })
    });
    let select_all = tick_box(
        move || {
            if state.get() == Tick::On {
                "Clear the selection"
            } else {
                "Select every repository shown"
            }
        },
        None,
        move || state.get(),
        IntoReactive::into_reactive(move || shown.with(Vec::is_empty)),
        move || {
            let select = state.get_untracked() != Tick::On;
            win.act(|app, cx| app.select_all_shown(select, cx))
        },
    );
    row()
        .flex_none()
        .mx_6()
        .h(px(HEADER_HEIGHT))
        .px_3()
        .gap_3()
        .border_1()
        .border_color(theme::border())
        .rounded_t(theme::RADIUS_LARGE)
        .bg(theme::secondary())
        .overflow_hidden()
        .style_when(move || selecting.get(), |s| s.bg(theme::accent()))
        .child(select_all)
        .child(region(
            move || selecting.get(),
            move |selecting| {
                if selecting {
                    bulk_actions(win).into_element()
                } else {
                    column_names().into_element()
                }
            },
        ))
}

fn column_names() -> impl IntoElement {
    row()
        .flex_1()
        .gap_3()
        .child(note("Repository").flex_1().pl(px(28.)))
        .child(note("Index").w(px(STATUS_WIDTH)).text_right())
        .child(view().w(px(ACTIONS_WIDTH)))
}

fn bulk_actions(win: Win) -> impl IntoElement {
    let bulk =
        move |glyph, label: &'static str, run: fn(&mut SearchApp, &mut Context<SearchApp>)| {
            text_button(Kind::Ghost, Scale::Small, Some(glyph), label, move || {
                win.act(run)
            })
        };
    let opens = |glyph, label: &'static str| {
        menu_trigger(
            Kind::Ghost,
            Scale::Small,
            Some(glyph),
            Some(Reactive::Static(label.into())),
            true,
        )
    };
    let tags = win.get(|app| app.manager.bulk_tags.clone());
    row()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            text(move || format!("{} selected", win.get(|app| app.selected_ids().len())))
                .flex_none()
                .pr_2()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(view().w(px(1.)).h(px(18.)).bg(theme::border()))
        .child(bulk(Icon::CloudDownload, "Pull", |app, cx| {
            let ids = app.selected_ids();
            app.pull_repos(ids, cx)
        }))
        .child(bulk(Icon::RefreshCw, "Update Index", |app, cx| {
            let ids = app.selected_ids();
            app.index_repos(&ids, IndexJob::Update, cx)
        }))
        .child(
            bulk(Icon::Hammer, "Rebuild", |app, cx| {
                let ids = app.selected_ids();
                app.index_repos(&ids, IndexJob::Rebuild, cx)
            })
            .tooltip(tip("Build the indexes again from every file")),
        )
        .child(dropdown(
            opens(Icon::Timer, "Auto Pull"),
            160.,
            interval_entries(None, move |every| {
                win.act(|app, cx| {
                    let ids = app.selected_ids();
                    app.set_pull_every(&ids, every, cx)
                })
            }),
        ))
        .child(dropdown(
            opens(Icon::HardDrive, "Index Location"),
            240.,
            location_entries(win, None, move |location| {
                win.act(|app, cx| {
                    let ids = app.selected_ids();
                    app.set_index_location(&ids, location, cx)
                })
            }),
        ))
        .child(
            view()
                .ml_2()
                .basis(px(240.))
                .flex_shrink(1.)
                .min_w(px(80.))
                .child(
                    field(&tags, "Tags to add, or -tag to remove")
                        .icon(Icon::Tag)
                        .on_submit(move || win.act(|app, cx| app.apply_bulk_tags(cx))),
                ),
        )
        .child(text_button(
            Kind::Ghost,
            Scale::Small,
            None,
            "Apply Tags",
            move || win.act(|app, cx| app.apply_bulk_tags(cx)),
        ))
        .child(view().flex_1())
        .child(
            bulk(Icon::Trash, "Remove", |app, cx| app.remove_selected(cx)).tooltip(tip(
                "Take them out of this workspace. Their files, indexes and tags are kept.",
            )),
        )
        .child(icon_button(
            Icon::Close,
            Scale::Small,
            "Clear the selection",
            move || win.act(|app, cx| app.select_all_shown(false, cx)),
        ))
}

// ----- the rows ------------------------------------------------------------------

/// The rows, then a note on what the page does.
fn rows(win: Win, shown: Shown) -> impl IntoElement {
    let area = element_ref();
    view()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            list(
                move || shown.with(Vec::len) + 1,
                move |at| {
                    let last = computed(move || at.index() + 1 == shown.with(Vec::len));
                    region(
                        move || {
                            let index = at.index();
                            shown.with(|repos| repos.get(index).map(|repo| repo.info.id.clone()))
                        },
                        move |id| match id {
                            Some(id) => repository(win, id, shown, last).into_element(),
                            None => notes().into_element(),
                        },
                    )
                },
            )
            .keys(move || {
                shown.with(|repos| {
                    let ids = repos.iter().map(|repo| repo.info.id.clone());
                    ids.chain([String::new()]).collect::<Vec<_>>()
                })
            })
            .estimated_item_size(px(60.))
            .element_ref(&area)
            .scrollbar(false)
            .flex_1(),
        )
        .child(bar(area))
}

fn notes() -> impl IntoElement {
    view().pt_4().pb_6().px_6().child(note("Click a repository for its tags, pull settings and where its index is kept. Tags such as mirror, dev or owner:alice choose what a search covers; every repository is also tagged with its branch, and sync:<interval> when dowse pulls it. Removing takes a repository out of this workspace only; its files, index and tags are kept. Where indexes are kept, and Explorer's menu, are under Settings."))
}

/// A repository's pulls, as its row shows them.
#[derive(Clone, PartialEq)]
struct Pulls {
    running: bool,
    last: Option<PullRecord>,
}

fn has_problem(repo: &RepoView) -> bool {
    matches!(
        repo.activity,
        IndexActivity::Failed(_) | IndexActivity::Missing
    )
}

fn repository(win: Win, id: String, shown: Shown, last: Memo<bool>) -> impl IntoElement {
    let id = Rc::new(id);
    let repo = {
        let id = id.clone();
        computed(move || shown.with(|repos| repos.iter().find(|repo| repo.info.id == *id).cloned()))
    };
    let pulls = {
        let id = id.clone();
        computed(move || {
            look(|cx| {
                let tasks = TaskHub::global(cx);
                let tasks = tasks.read(cx);
                Pulls {
                    running: tasks.is_pulling(&id),
                    last: tasks.last_pull(&id).cloned(),
                }
            })
        })
    };
    let is_git = {
        let id = id.clone();
        computed(move || win.get(|app| app.manager.is_git(&id)))
    };
    let selected = {
        let id = id.clone();
        computed(move || win.get(|app| app.manager.selected.contains(&*id)))
    };
    let expanded = {
        let id = id.clone();
        computed(move || win.get(|app| app.manager.expanded.as_deref() == Some(id.as_str())))
    };
    let (picked, opened, shown_id) = (id.clone(), id.clone(), id.clone());
    let name = repo.with_untracked(|repo| {
        repo.as_ref()
            .map_or_else(String::new, |repo| repo.info.name.clone())
    });
    let line_of_row = row()
        .gap_3()
        .px_3()
        .py_2()
        .cursor_pointer()
        .hover(|s| s.bg(theme::accent()))
        .style_when(move || selected.get(), |s| s.bg(theme::accent()))
        .on_press(move || win.act(|app, cx| app.toggle_expanded_repo(&opened, cx)))
        .child(tick_box(
            format!("Select {name}"),
            None,
            move || if selected.get() { Tick::On } else { Tick::Off },
            Reactive::Static(false),
            move || win.act(|app, cx| app.toggle_selected(&picked, cx)),
        ))
        .child(
            live_icon(
                move || {
                    if is_git.get() {
                        Icon::FolderGit2
                    } else {
                        Icon::Folder
                    }
                },
                16.,
            )
            .tint_color(move || {
                if repo.with(|repo| repo.as_ref().is_some_and(has_problem)) {
                    theme::danger()
                } else {
                    theme::muted()
                }
            }),
        )
        .child(
            view()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    row()
                        .gap_2()
                        .min_w_0()
                        .child(
                            text(name)
                                .flex_none()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(region(
                            move || repo.with(|repo| repo.as_ref().map(|repo| repo.info.clone())),
                            move |info| info.map(|info| chips(&info)),
                        )),
                )
                .child(
                    line(shown_id.to_string())
                        .text_xs()
                        .text_color(theme::muted()),
                ),
        )
        .child(status(repo, pulls))
        .child(actions(win, id.clone(), repo, pulls, is_git, expanded));
    // The table's sides, and its bottom under the last row.
    view().px_6().child(
        view()
            .border_l_1()
            .border_r_1()
            .border_b_1()
            .border_color(theme::border())
            .style_when(move || last.get(), |s| s.rounded_b(theme::RADIUS_LARGE))
            .overflow_hidden()
            .child(line_of_row)
            .child(when(
                move || expanded.get(),
                move || details(win, id.clone(), repo, is_git),
            )),
    )
}

fn chips(info: &dowse::engine::repo::RepoInfo) -> View {
    row()
        .flex_1()
        .min_w_0()
        .flex_wrap()
        .gap_1()
        .children(
            info.branch
                .clone()
                .map(|branch| chip(Some(Icon::GitBranch), branch, None)),
        )
        .children(info.pull_every.map(|every| {
            chip(
                Some(Icon::Timer),
                format!("pull every {every}"),
                Some(theme::foreground()),
            )
        }))
        .children(
            info.tags
                .iter()
                .map(|tag| chip(Some(Icon::Tag), tag_label(tag), None))
                .collect::<Vec<_>>(),
        )
}

/// Where the index stands, and what the last pull said.
fn status(repo: Memo<Option<RepoView>>, pulls: Memo<Pulls>) -> impl IntoElement {
    view()
        .w(px(STATUS_WIDTH))
        .flex_none()
        .items_end()
        .gap(px(2.))
        .child(
            row()
                .gap_1()
                .max_w(px(STATUS_WIDTH))
                .child(when(
                    move || repo.with(|repo| repo.as_ref().is_some_and(RepoView::is_busy)),
                    || spinner(12.),
                ))
                .child(
                    line(move || {
                        repo.with(|repo| {
                            repo.as_ref()
                                .map_or_else(String::new, RepoView::index_summary)
                        })
                    })
                    .text_xs()
                    .text_color(move || {
                        if repo.with(|repo| repo.as_ref().is_some_and(has_problem)) {
                            theme::danger()
                        } else {
                            theme::muted()
                        }
                    }),
                ),
        )
        .child(region(
            move || pulls.get(),
            |pulls| match pulls {
                Pulls { running: true, .. } => Some(
                    row()
                        .gap_1()
                        .child(spinner(12.))
                        .child(note("Pulling…"))
                        .into_element(),
                ),
                Pulls {
                    last: Some(record), ..
                } => {
                    let said = format!(
                        "{} · {}",
                        record.summary,
                        format::ago(record.at, SystemTime::now())
                    );
                    Some(
                        line(said.clone())
                            .max_w(px(STATUS_WIDTH))
                            .text_xs()
                            .text_color(if record.ok {
                                theme::success()
                            } else {
                                theme::danger()
                            })
                            .tooltip(tip(said))
                            .into_element(),
                    )
                }
                _ => None,
            },
        ))
}

fn actions(
    win: Win,
    id: Rc<String>,
    repo: Memo<Option<RepoView>>,
    pulls: Memo<Pulls>,
    is_git: Memo<bool>,
    expanded: Memo<bool>,
) -> impl IntoElement {
    let more =
        |label: &'static str, glyph, run: fn(&mut SearchApp, &str, &mut Context<SearchApp>)| {
            let id = id.clone();
            entry(label, move || win.act(|app, cx| run(app, &id, cx)))
                .icon(glyph)
                .into_element()
        };
    let menu = vec![
        more("Rebuild Index", Icon::Hammer, |app, id, cx| {
            app.index_repos(&[id.to_string()], IndexJob::Rebuild, cx)
        }),
        more("Show in File Manager", Icon::FolderOpen, |_, id, _| {
            crate::system::reveal(Path::new(id))
        }),
        more("Copy Path", Icon::Copy, |app, id, cx| app.copy_path(id, cx)),
        separator(),
        more("Remove from Workspace", Icon::Trash, |app, id, cx| {
            app.remove_repository(id, cx)
        }),
    ];
    let (pulled, indexed, opened) = (id.clone(), id.clone(), id.clone());
    let opens = icon_button(
        Icon::ChevronDown,
        Scale::Small,
        "Tags and pull settings",
        move || win.act(|app, cx| app.toggle_expanded_repo(&opened, cx)),
    )
    .accessibility_state(move || AccessibilityState {
        expanded: Some(expanded.get()),
        ..Default::default()
    })
    .style_when(move || expanded.get(), |s| s.rotate(deg(180.)));
    row()
        .flex_none()
        .gap(px(2.))
        .child(
            icon_button(
                Icon::CloudDownload,
                Scale::Small,
                "Pull: fetch, and fast-forward the default branch when it is safe",
                move || win.act(|app, cx| app.pull_repos(vec![pulled.to_string()], cx)),
            )
            .disabled(move || !is_git.get() || pulls.with(|pulls| pulls.running)),
        )
        .child(
            icon_button(
                Icon::RefreshCw,
                Scale::Small,
                "Update the index, reading only the files that changed",
                move || win.act(|app, cx| app.queue_index(&indexed, cx)),
            )
            .disabled(move || {
                repo.with(|repo| {
                    repo.as_ref().is_none_or(|repo| {
                        repo.is_busy() || repo.activity == IndexActivity::Missing
                    })
                })
            }),
        )
        .child(dropdown(
            menu_trigger(Kind::Ghost, Scale::Small, Some(Icon::Ellipsis), None, false)
                .label("More"),
            220.,
            menu,
        ))
        .child(opens)
}

// ----- a repository's settings ---------------------------------------------------

/// A repository's tags, pull settings and index location, below its row.
fn details(
    win: Win,
    id: Rc<String>,
    repo: Memo<Option<RepoView>>,
    is_git: Memo<bool>,
) -> impl IntoElement {
    let label = |words: &'static str| {
        text(words)
            .w(px(LABEL_WIDTH))
            .flex_none()
            .text_sm()
            .text_color(theme::muted())
    };
    let every = move || repo.with(|repo| repo.as_ref().and_then(|repo| repo.info.pull_every));
    let tags = win
        .get(|app| app.tag_inputs.get(&*id).cloned())
        .map(|input| {
            let (entered, left) = (id.clone(), id.clone());
            field(&input, "Add tags: mirror dev owner:alice project:billing")
                .icon(Icon::Tag)
                .on_submit(move || win.act(|app, cx| app.save_typed_tags(&entered, cx)))
                .on_blur(move || win.act(|app, cx| app.save_typed_tags(&left, cx)))
        });
    let located = id.clone();
    view()
        .pl(px(64.))
        .pr_3()
        .py_3()
        .gap_3()
        .bg(theme::secondary())
        .border_t_1()
        .border_color(theme::border())
        .child(
            row()
                .gap_3()
                .child(label("Tags"))
                .child(view().flex_1().children(tags)),
        )
        .child(
            row()
                .gap_3()
                .child(label("Pull"))
                .child(region(
                    move || is_git.get(),
                    move |is_git| pull_every(win, id.clone(), every, is_git),
                ))
                .child(
                    note(move || {
                        if is_git.get() {
                            "Fetches origin, then fast-forwards the default branch when it is checked out, has no uncommitted changes and no commits of its own. Otherwise it only fetches, and says why."
                        } else {
                            "Only git repositories can be pulled."
                        }
                    })
                    .flex_1()
                    .min_w_0(),
                ),
        )
        .child(
            row()
                .items_start()
                .gap_3()
                .child(label("Index").pt_1())
                .child(index_location(win, located, repo)),
        )
}

/// Where a repository's index is kept, to change, and its folder.
fn index_location(win: Win, id: Rc<String>, repo: Memo<Option<RepoView>>) -> impl IntoElement {
    let asked = id.clone();
    let own = computed(move || win.look(|app, cx| app.hub.read(cx).own_index_location(&asked)));
    let default =
        computed(move || win.look(|app, cx| app.hub.read(cx).index_settings().location()));
    let external =
        computed(move || own.get().unwrap_or_else(|| default.get()) == IndexLocation::External);
    let folder = computed(move || {
        repo.with(|repo| {
            let dir = repo.as_ref()?.index_dir.as_deref()?;
            Some(display_path(dir))
        })
    });
    let warning = computed(move || repo.with(|repo| repo.as_ref()?.note.clone()));
    row()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap_3()
        .child(dropdown(
            menu_trigger(
                Kind::Outline,
                Scale::Small,
                Some(Icon::HardDrive),
                Some(IntoReactive::into_reactive(move || match own.get() {
                    Some(location) => location_label(location).to_string(),
                    None => format!("{} (default)", location_label(default.get())),
                })),
                true,
            ),
            240.,
            location_entries(win, Some(Rc::new(move || own.get())), move |location| {
                win.act(|app, cx| {
                    app.set_index_location(std::slice::from_ref(&*id), location, cx)
                })
            }),
        ))
        .child(
            view()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(note(move || {
                    if external.get() {
                        "Kept outside the repository, where cleaning it cannot delete the index. The tgrep command line finds it with --index-path."
                    } else {
                        "Kept in the repository's .tgrep, where the tgrep command line finds it. Cleaning ignored files deletes it, and dowse builds it again."
                    }
                }))
                .child(region(
                    move || folder.get().map(|folder| (folder, external.get())),
                    |place| {
                        place.map(|(folder, external)| {
                            let option = format!("--index-path \"{folder}\"");
                            row()
                                .gap_1()
                                .min_h(px(24.))
                                .child(line(folder).text_xs().text_color(theme::muted()))
                                .children(external.then(|| {
                                    icon_button(
                                        Icon::Copy,
                                        Scale::Small,
                                        "Copy tgrep's --index-path option for this index",
                                        move || crate::system::copy(option.clone()),
                                    )
                                }))
                        })
                    },
                ))
                .child(region(
                    move || warning.get(),
                    |warning| warning.map(|warning| note(warning).text_color(theme::warning())),
                )),
        )
}

/// How often a repository is pulled, to change where it can be.
fn pull_every(
    win: Win,
    id: Rc<String>,
    every: impl Fn() -> Option<Interval> + Copy + 'static,
    is_git: bool,
) -> AnyElement {
    let label = IntoReactive::into_reactive(move || match every() {
        Some(every) => format!("Every {every}"),
        None => "Never".to_string(),
    });
    if !is_git {
        return text_button(Kind::Outline, Scale::Small, Some(Icon::Timer), label, || {})
            .disabled(true)
            .into_element();
    }
    dropdown(
        menu_trigger(
            Kind::Outline,
            Scale::Small,
            Some(Icon::Timer),
            Some(label),
            true,
        ),
        160.,
        interval_entries(Some(Rc::new(every)), move |every| {
            win.act(|app, cx| app.set_pull_every(std::slice::from_ref(&*id), every, cx))
        }),
    )
    .into_element()
}
