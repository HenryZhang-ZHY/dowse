//! An owner's repositories on GitHub, to clone.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use nsh_core::prelude::*;

use super::{HEADER_HEIGHT, chosen, interval_entries};
use crate::entity::look;
use crate::state::app::SearchApp;
use crate::state::manager::{ListingState, RemoteStatus};
use crate::state::tasks::TaskHub;
use crate::ui::*;
use crate::views::Win;
use dowse::app::format;
use dowse::engine::github::{self, CloneMode, RemoteRepo};
use dowse::engine::repo;
use dowse::engine::tasks::TaskKind;

const ROW_HEIGHT: f32 = 56.;
const LANGUAGE_WIDTH: f32 = 110.;
const SIZE_WIDTH: f32 = 70.;
const PUSHED_WIDTH: f32 = 80.;
const STATUS_WIDTH: f32 = 150.;

/// What every row is compared with to say where its repository stands.
#[derive(Clone, Copy)]
struct Local {
    statuses: Memo<HashMap<String, RemoteStatus>>,
    root: Memo<Option<PathBuf>>,
}

impl Local {
    fn new(win: Win) -> Self {
        Self {
            statuses: computed(move || win.look(|app, cx| app.remote_statuses(cx))),
            root: computed(move || win.get(SearchApp::destination_root)),
        }
    }

    /// Where `repo` stands on this machine, in a binding.
    fn status(self, app: &SearchApp, repo: &RemoteRepo) -> RemoteStatus {
        self.statuses.with(|statuses| {
            self.root
                .with(|root| app.remote_status(repo, statuses, root.as_ref()))
        })
    }
}

fn clonable(status: &RemoteStatus) -> bool {
    matches!(status, RemoteStatus::Available | RemoteStatus::Failed(_))
}

pub fn section(win: Win) -> impl IntoElement {
    let local = Local::new(win);
    view()
        .flex_1()
        .min_h_0()
        .child(source(win))
        .child(filters(win))
        .child(region(
            move || win.get(body),
            move |body| match body {
                Body::Waiting => view().flex_1().into_element(),
                Body::Nothing {
                    glyph,
                    title,
                    detail,
                } => empty_state(glyph, theme::muted(), title, detail).into_element(),
                Body::Table => table(win, local).into_element(),
            },
        ))
        .child(clone_bar(win))
}

// ----- whose -------------------------------------------------------------------

/// What the listing says of itself, and whether that is an error.
fn listing_status(app: &SearchApp) -> (String, bool) {
    let listing = &app.manager.github.listing;
    let owner = &listing.owner;
    let listed = listing.repos().len();
    let repositories = format::plural(listed, "repository", "repositories");
    let said = match &listing.state {
        ListingState::NotLoaded => String::new(),
        ListingState::Loading => match listing.progress.pages {
            0 => format!("Listing the repositories of {owner}…"),
            pages => format!(
                "Listing {owner}… {repositories}, {} of {pages} pages",
                listing.progress.pages_done
            ),
        },
        ListingState::Loaded => format!("{repositories} of {owner}"),
        ListingState::Stopped if listed == 0 => {
            format!("Stopped before GitHub answered for {owner}")
        }
        ListingState::Stopped => format!("Stopped after {repositories} of {owner}"),
        ListingState::Failed(error) if listed > 0 => {
            return (format!("{repositories} listed, then: {error}"), true);
        }
        ListingState::Failed(error) => return (error.clone(), true),
    };
    (said, false)
}

fn source(win: Win) -> impl IntoElement {
    let owner = win.get(|app| app.manager.github.owner.clone());
    let loading = computed(move || win.get(|app| app.manager.github.listing.is_loading()));
    let status = computed(move || win.get(listing_status));
    let load = region(
        move || {
            win.get(|app| {
                let listing = &app.manager.github.listing;
                (listing.is_loading(), !listing.repos().is_empty())
            })
        },
        move |(loading, listed)| {
            if loading {
                text_button(
                    Kind::Outline,
                    Scale::Small,
                    Some(Icon::CircleStop),
                    "Stop",
                    move || win.act(|app, cx| app.stop_github(cx)),
                )
                .tooltip(tip("Stop listing, keeping the repositories listed so far"))
            } else {
                text_button(
                    Kind::Outline,
                    Scale::Small,
                    Some(Icon::RefreshCw),
                    if listed { "Refresh" } else { "List" },
                    move || win.act(|app, cx| app.load_github(cx)),
                )
                .tooltip(tip(
                    "List the owner's repositories with the GitHub CLI (gh)",
                ))
            }
        },
    );
    row()
        .flex_none()
        .px_6()
        .pt_4()
        .gap_3()
        .child(
            view().w(px(340.)).flex_none().child(
                field(&owner, "Owner, or empty for your own")
                    .icon(Icon::Users)
                    .on_submit(move || win.act(|app, cx| app.load_github(cx))),
            ),
        )
        .child(load)
        .child(
            row()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .child(when(move || loading.get(), || spinner(12.)))
                .child(
                    line(move || status.with(|(said, _)| said.clone()))
                        .text_xs()
                        .text_color(move || {
                            if status.with(|(_, error)| *error) {
                                theme::danger()
                            } else {
                                theme::muted()
                            }
                        })
                        .tooltip(tip(move || status.with(|(said, _)| said.clone()))),
                ),
        )
        .child(region(
            move || win.get(|app| app.manager.github.me.clone()),
            |me| {
                me.map(|me| {
                    row()
                        .flex_none()
                        .gap_1()
                        .child(icon(Icon::CircleUser, 12.).tint_color(theme::muted()))
                        .child(note(format!("Signed in to gh as {me}")))
                })
            },
        ))
}

fn filters(win: Win) -> impl IntoElement {
    let filter = win.get(|app| app.manager.github.filter.clone());
    let option = |label: &'static str,
                  on: fn(&SearchApp) -> bool,
                  set: fn(bool) -> (Option<bool>, Option<bool>)| {
        tick_box(
            label,
            Some(label),
            move || if win.get(on) { Tick::On } else { Tick::Off },
            Reactive::Static(false),
            move || {
                win.act(|app, cx| {
                    let (forks, archived) = set(!on(app));
                    app.set_remote_option(forks, archived, cx)
                })
            },
        )
    };
    row()
        .flex_none()
        .px_6()
        .pt_3()
        .pb_2()
        .gap_3()
        .child(
            view().w(px(420.)).child(
                field(&filter, "Filter by name, description or language")
                    .icon(Icon::Search)
                    .clearable()
                    .on_change(move || win.act(|app, cx| app.refilter_github(cx))),
            ),
        )
        .child(option(
            "Forks",
            |app| app.manager.github.forks,
            |on| (Some(on), None),
        ))
        .child(option(
            "Archived",
            |app| app.manager.github.archived,
            |on| (None, Some(on)),
        ))
        .child(view().flex_1())
        .child(note(move || {
            win.get(|app| {
                let github = &app.manager.github;
                match (github.visible.len(), github.listing.repos().len()) {
                    (_, 0) => String::new(),
                    (shown, listed) if shown == listed => format!("{shown} shown"),
                    (shown, listed) => format!("{shown} of {listed} shown"),
                }
            })
        }))
}

/// What the table's place shows.
#[derive(Clone, PartialEq)]
enum Body {
    Waiting,
    Nothing {
        glyph: Icon,
        title: &'static str,
        detail: String,
    },
    Table,
}

fn body(app: &SearchApp) -> Body {
    let github = &app.manager.github;
    if !github.visible.is_empty() {
        return Body::Table;
    }
    let listed = github.listing.repos().len();
    let (glyph, title, detail) = match &github.listing.state {
        ListingState::NotLoaded | ListingState::Loading => return Body::Waiting,
        ListingState::Failed(error) if listed == 0 => (
            Icon::Github,
            "Could not list the repositories",
            error.clone(),
        ),
        ListingState::Stopped if listed == 0 => (
            Icon::CircleStop,
            "Listing stopped",
            "List again to see the owner's repositories.".into(),
        ),
        _ if listed == 0 => (
            Icon::Search,
            "The owner has no repositories you can see",
            String::new(),
        ),
        _ => (
            Icon::Search,
            "No repositories match; forks and archived ones are hidden unless ticked",
            String::new(),
        ),
    };
    Body::Nothing {
        glyph,
        title,
        detail,
    }
}

// ----- the table -----------------------------------------------------------------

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
                        move || win.get(|app| app.manager.github.visible.len()),
                        move |at| {
                            region(
                                move || {
                                    let index = at.index();
                                    win.get(|app| {
                                        let github = &app.manager.github;
                                        let repo = *github.visible.get(index)?;
                                        github.listing.repos().get(repo).cloned()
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
    let selected = computed(move || win.get(|app| app.manager.github.selected.len()));
    let state = computed(move || {
        win.get(|app| {
            let github = &app.manager.github;
            let repos = github.listing.repos();
            let shown = || github.visible.iter().map(|index| &repos[*index]);
            let picked = shown()
                .filter(|repo| github.selected.contains(&repo.full_name))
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
                win.act(|app, cx| app.select_all_remote(select, cx))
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
                        .child(text_button(
                            Kind::Ghost,
                            Scale::Small,
                            Some(Icon::Close),
                            "Clear",
                            move || win.act(|app, cx| app.select_all_remote(false, cx)),
                        ))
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
fn joinable(app: &SearchApp, root: Option<&PathBuf>, full_name: &str) -> Option<PathBuf> {
    let folder = github::clone_destination(root?, full_name);
    let id = repo::identity(&folder).to_string_lossy().into_owned();
    (!app.members.contains(&id)).then_some(folder)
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
        computed(move || win.get(|app| app.manager.github.selected.contains(&*name)))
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
                win.act(|app, cx| app.toggle_remote(&pressed, cx))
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
            move || win.act(|app, cx| app.toggle_remote(&ticked, cx)),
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
            Some(folder) => text_button(
                Kind::Ghost,
                Scale::Small,
                Some(Icon::Plus),
                "Add to Workspace",
                move || win.act(|app, cx| app.add_repositories(vec![folder.clone()], cx)),
            )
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

// ----- where to --------------------------------------------------------------------

/// Where and how the chosen repositories are cloned.
fn clone_bar(win: Win) -> impl IntoElement {
    let (destination, tags) = win.get(|app| {
        let github = &app.manager.github;
        (github.destination.clone(), github.tags.clone())
    });
    let root = computed(move || win.get(SearchApp::destination_root));
    let picked = computed(move || win.get(|app| app.manager.github.selected.len()));
    let mode = computed(move || win.get(|app| app.manager.github.mode));
    let every = computed(move || win.get(|app| app.manager.github.pull_every));
    let modes = CloneMode::ALL
        .into_iter()
        .map(|option| {
            entry(
                format!("{}: {}", option.label(), option.describe()),
                move || {
                    win.act(|app, cx| {
                        app.manager.github.mode = option;
                        cx.notify();
                    })
                },
            )
            .checked(move || mode.get() == option)
            .into_element()
        })
        .collect();
    let label = |words: &'static str| {
        text(words)
            .w(px(70.))
            .flex_none()
            .text_sm()
            .text_color(theme::muted())
    };
    view()
        .flex_none()
        .mx_6()
        .my_4()
        .p_3()
        .gap_2()
        .border_1()
        .border_color(theme::border())
        .rounded(theme::RADIUS_LARGE)
        .bg(theme::secondary())
        .child(
            row()
                .gap_2()
                .child(label("Clone into"))
                .child(
                    view().flex_1().child(
                        field(&destination, "Folder to clone into, as <folder>/<owner>/<name>")
                            .icon(Icon::Folder),
                    ),
                )
                .child(text_button(
                    Kind::Outline,
                    Scale::Small,
                    None,
                    "Browse…",
                    move || win.act(|app, cx| app.browse_destination(cx)),
                )),
        )
        .child(
            row()
                .gap_2()
                .child(label("Options"))
                .child(dropdown(
                    menu_trigger(
                        Kind::Outline,
                        Scale::Small,
                        Some(Icon::GitCommitHorizontal),
                        Some(IntoReactive::into_reactive(move || mode.get().label())),
                        true,
                    )
                    .tooltip(tip(move || mode.get().describe())),
                    420.,
                    modes,
                ))
                .child(dropdown(
                    menu_trigger(
                        Kind::Outline,
                        Scale::Small,
                        Some(Icon::Timer),
                        Some(IntoReactive::into_reactive(move || match every.get() {
                            Some(every) => format!("Pull every {every}"),
                            None => "No auto pull".to_string(),
                        })),
                        true,
                    ),
                    160.,
                    interval_entries(Some(Rc::new(move || every.get())), move |every| {
                        win.act(|app, cx| {
                            app.manager.github.pull_every = every;
                            cx.notify();
                        })
                    }),
                ))
                .child(
                    view()
                        .w(px(260.))
                        .child(field(&tags, "Tags for the clones, e.g. mirror").icon(Icon::Tag)),
                )
                .child(view().flex_1())
                .child(
                    text_button(
                        Kind::Primary,
                        Scale::Small,
                        Some(Icon::Download),
                        move || match picked.get() {
                            0 => "Clone".to_string(),
                            picked => format!(
                                "Clone {}",
                                format::plural(picked, "repository", "repositories")
                            ),
                        },
                        move || win.act(|app, cx| app.clone_selected(cx)),
                    )
                    .disabled(move || picked.get() == 0 || root.with(Option::is_none)),
                ),
        )
        .child(note(move || {
            let limit = look(|cx| TaskHub::global(cx).read(cx).limit(TaskKind::Clone));
            root.with(|root| match root {
                Some(root) => format!(
                    "Each goes to {}, tagged owner:<owner>, and joins this workspace when it finishes. Clones run in the background, {limit} at a time; see Tasks.",
                    github::clone_destination(root, "<owner>/<name>").display()
                ),
                None => "Choose the folder clones go under; each goes to <folder>/<owner>/<name>.".to_string(),
            })
        }))
}
