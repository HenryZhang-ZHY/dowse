//! The results: a line that sums them up, and their snippets as cards, or a
//! note where there is nothing to show.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use nsh_core::element::ViewableItems;
use nsh_core::prelude::*;

use super::commands::Cmd;
use super::highlight::{code_line, highlight};
use super::{Win, secondary, table, welcome};
use crate::entity::Entity;
use crate::state::app::{SearchApp, full_path};
use crate::state::scroll::{ListOffset, ListScroll, ScrollTo};
use crate::state::table::{ResultsTable, ResultsView};
use crate::state::tabs::file_key;
use crate::ui::*;
use dowse::app::format;
use dowse::engine::repo::RepoInfo;
use dowse::engine::search::{FileMatch, SearchOutcome, Snippet, SnippetLine};
use dowse::engine::table::ExportFormat;

/// Matching lines shown per file before "Show more".
const COLLAPSED_MATCH_LINES: usize = 6;
const LINE_NUMBER_WIDTH: f32 = 60.;

/// What the results' place shows.
#[derive(Clone, PartialEq)]
enum Shown {
    QueryError(String),
    NothingInScope(usize),
    Searching,
    Tips,
    NoMatches { filtered: bool },
    Table(Entity<ResultsTable>),
    Snippets { tab: usize },
}

fn shown(win: Win) -> Shown {
    win.look(|app, cx| {
        let tab = app.tab();
        let repos = app.repo_views(cx);
        if let Some(error) = &tab.query_error {
            return Shown::QueryError(error.clone());
        }
        if app.in_scope(&repos).next().is_none() {
            return Shown::NothingInScope(repos.len());
        }
        let Some(results) = &tab.results else {
            return if tab.searching {
                Shown::Searching
            } else {
                Shown::Tips
            };
        };
        if results.visible.is_empty() {
            return Shown::NoMatches {
                filtered: !tab.facet_filter.is_empty(),
            };
        }
        match (&tab.table, tab.view) {
            (Some(table), ResultsView::Table) => Shown::Table(table.clone()),
            _ => Shown::Snippets { tab: tab.id },
        }
    })
}

pub fn results(win: Win) -> impl IntoElement {
    view()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(summary(win))
        .child(region(
            move || shown(win),
            move |shown| match shown {
                Shown::QueryError(error) => {
                    empty_state(Icon::TriangleAlert, theme::danger(), "Invalid query", error)
                        .into_element()
                }
                Shown::NothingInScope(total) => empty_state(
                    Icon::Tag,
                    theme::muted(),
                    "No repositories in scope",
                    format!(
                        "The selected tags match none of your {}. Change the scope above.",
                        format::plural(total, "repository", "repositories")
                    ),
                )
                .into_element(),
                Shown::Searching => view().flex_1().into_element(),
                Shown::Tips => welcome::tips(win).into_element(),
                Shown::NoMatches { filtered } => empty_state(
                    Icon::Search,
                    theme::muted(),
                    "No results",
                    if filtered {
                        "Nothing matches with the current filters. Try clearing them."
                    } else {
                        "Try a shorter query, turn off whole word or case matching, widen the path filter, or widen the scope."
                    },
                )
                .into_element(),
                Shown::Table(rows) => table::table(win, rows).into_element(),
                Shown::Snippets { .. } => {
                    snippets(win, win.get(|app| app.tab().scroll.clone())).into_element()
                }
            },
        ))
}

// ----- summary ---------------------------------------------------------------

fn summary(win: Win) -> impl IntoElement {
    row()
        .flex_none()
        .flex_wrap()
        .gap_2()
        .px_4()
        .py(px(4.))
        .min_h(px(36.))
        .child(when(
            move || win.get(|app| app.tab().searching),
            || spinner(14.),
        ))
        .child(
            line(move || win.get(summary_text))
                .flex_1()
                .min_w(px(240.))
                .text_sm()
                .text_color(theme::muted()),
        )
        .child(when(
            move || win.get(|app| app.tab().results.is_some()),
            move || controls(win),
        ))
}

fn summary_text(app: &SearchApp) -> String {
    let tab = app.tab();
    let Some(results) = &tab.results else {
        return if tab.searching {
            "Searching…".into()
        } else {
            String::new()
        };
    };
    let outcome = &results.outcome;
    let files = format::plural(outcome.files.len(), "file", "files");
    let mut parts = vec![if outcome.matched_lines == 0 && !outcome.files.is_empty() {
        files
    } else {
        format!(
            "{} in {files}",
            format::plural(outcome.matched_lines, "result", "results"),
        )
    }];
    if outcome.repos > 1 {
        let mut ids: Vec<&str> = outcome
            .files
            .iter()
            .map(|file| file.repo.id.as_str())
            .collect();
        ids.dedup();
        parts[0].push_str(&format!(
            " across {}",
            format::plural(ids.len(), "repository", "repositories")
        ));
    }
    if results.visible.len() != outcome.files.len() {
        parts.push(format!(
            "showing {}",
            format::plural(results.visible.len(), "file", "files")
        ));
    }
    parts.push(format!(
        "searched {} of {}",
        format::count(outcome.searched_files),
        format::plural(outcome.corpus_files, "file", "files"),
    ));
    parts.push(format::duration(outcome.elapsed));
    if outcome.unindexed_repos > 0 {
        parts.push(format!(
            "{} without an index, scanned",
            format::plural(outcome.unindexed_repos, "repository", "repositories")
        ));
    }
    if tab.searching {
        parts.push("some repositories are still loading".into());
    }
    if outcome.truncated {
        parts.push("result limit reached, refine the query".into());
    }
    parts.join(" · ")
}

/// Switch between snippets and the table, and export or copy the rows.
fn controls(win: Win) -> impl IntoElement {
    row()
        .flex_none()
        .gap_2()
        .child(
            view()
                .child(segmented(
                    vec![
                        (
                            ResultsView::Snippets,
                            Some(Icon::Rows3),
                            Reactive::Static("Snippets".into()),
                        ),
                        (
                            ResultsView::Table,
                            Some(Icon::Table),
                            Reactive::Static("Table".into()),
                        ),
                    ],
                    move || win.get(|app| app.tab().view),
                    move |view| win.act(|app, cx| app.set_view(view, cx)),
                ))
                .tooltip(tip(
                    Cmd::ToggleResultsView.tip("Snippets, or a table to sort")
                )),
        )
        .child(dropdown(
            menu_trigger(
                Kind::Ghost,
                Scale::Small,
                Some(Icon::Download),
                Some(Reactive::Static("Export".into())),
                true,
            )
            .tooltip(tip("Save or copy the matching lines as a table")),
            280.,
            export_menu(win),
        ))
}

fn export_menu(win: Win) -> Vec<AnyElement> {
    let mut entries: Vec<AnyElement> = ExportFormat::ALL
        .into_iter()
        .map(|format| {
            entry(format!("Export as {}…", format.label()), move || {
                win.act(|app, cx| app.export_results(format, cx))
            })
            .icon(Icon::Download)
            .shortcut(
                (format == ExportFormat::Csv)
                    .then(|| Cmd::ExportResults.shortcut())
                    .flatten(),
            )
            .into_element()
        })
        .collect();
    entries.push(separator());
    for (label, format) in [
        ("Copy as TSV, for spreadsheets", ExportFormat::Tsv),
        ("Copy as Markdown", ExportFormat::Markdown),
    ] {
        entries.push(
            entry(label, move || {
                win.act(|app, cx| app.copy_results(format, cx))
            })
            .icon(Icon::Copy)
            .into_element(),
        );
    }
    entries
}

// ----- snippets --------------------------------------------------------------

/// A file's results as they are drawn. Two are the same when they are of the
/// same search.
#[derive(Clone)]
struct Card {
    outcome: Arc<SearchOutcome>,
    /// Which of the outcome's files.
    file: usize,
    expanded: bool,
}

impl PartialEq for Card {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.outcome, &other.outcome)
            && self.file == other.file
            && self.expanded == other.expanded
    }
}

impl Card {
    fn at(app: &SearchApp, index: usize) -> Option<Self> {
        let tab = app.tab();
        let results = tab.results.as_ref()?;
        let file = *results.visible.get(index)?;
        let expanded = tab.expanded.contains(&file_key(results.file(index)?));
        Some(Self {
            outcome: results.outcome.clone(),
            file,
            expanded,
        })
    }
}

/// The cards, scrolled where `scrolled` says and telling it where they are.
fn snippets(win: Win, scrolled: ListScroll) -> impl IntoElement {
    let area = element_ref();
    let visible: Rc<Cell<Option<(usize, usize)>>> = Rc::default();
    follow(scrolled.clone(), area, visible.clone());
    let measuring = Rc::new(Cell::new(false));
    view()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            list(
                move || {
                    win.get(|app| {
                        let results = app.tab().results.as_ref();
                        results.map_or(0, |results| results.visible.len())
                    })
                },
                move |at| {
                    region(
                        move || win.get(|app| Card::at(app, at.index())),
                        move |card| card.map(|card| file_card(win, card)),
                    )
                },
            )
            .keys(move || {
                win.get(|app| {
                    let results = app.tab().results.as_ref();
                    results.map_or_else(Vec::new, |results| results.visible.clone())
                })
            })
            .estimated_item_size(px(180.))
            .element_ref(&area)
            .scrollbar(false)
            .flex_1()
            .on_viewable_items_change(move |items: &ViewableItems| visible.set(items.viewable))
            .on_scroll(move |_: &ScrollEvent| {
                if measuring.replace(true) {
                    return;
                }
                let (scrolled, measuring) = (scrolled.clone(), measuring.clone());
                spawn(async move {
                    if let Some(place) = area.measure_scroll_position().await {
                        scrolled.set_top(ListOffset {
                            index: place.index as usize,
                            offset: place.offset.0,
                        });
                    }
                    measuring.set(false);
                });
            }),
        )
        .child(bar(area))
}

/// Scroll the list `area` where the state asks.
fn follow(scrolled: ListScroll, area: ElementRef, visible: Rc<Cell<Option<(usize, usize)>>>) {
    let done = Cell::new(0);
    effect(move || {
        let (count, to) = scrolled.request();
        if done.replace(count) == count {
            return;
        }
        let Some(to) = to else { return };
        let visible = visible.clone();
        nsh_core::element::after_render(move || match to {
            ScrollTo::Top(top) => {
                area.scroll_to_index(top.index as u32, percentage(0.), px(top.offset), false)
            }
            ScrollTo::Reveal(index) => {
                let shown = visible
                    .get()
                    .is_some_and(|(first, last)| (first..=last).contains(&index));
                if !shown {
                    area.scroll_to_index(index as u32, percentage(0.), px(0.), false);
                }
            }
        });
    });
}

/// The snippets to show for a file, and how many matching lines they leave
/// out when collapsed.
fn visible_snippets(file: &FileMatch, expanded: bool) -> (&[Snippet], usize) {
    if expanded {
        return (&file.snippets, 0);
    }
    let mut shown_matches = 0;
    let mut count = 0;
    for snippet in &file.snippets {
        if count > 0 && shown_matches >= COLLAPSED_MATCH_LINES {
            break;
        }
        shown_matches += snippet.lines.iter().filter(|line| line.is_match).count();
        count += 1;
    }
    (&file.snippets[..count], file.kept_lines() - shown_matches)
}

/// Where a repository is, on a card.
pub fn repo_chip(repo: &RepoInfo) -> impl IntoElement {
    row()
        .flex_none()
        .gap_1()
        .px(px(6.))
        .py(px(2.))
        .rounded(theme::RADIUS)
        .border_1()
        .border_color(theme::border())
        .bg(theme::background())
        .child(icon(Icon::FolderGit2, 12.).tint_color(theme::muted()))
        .child(text(repo.name.clone()).text_xs())
        .children(repo.branch.clone().map(|branch| {
            row()
                .gap_1()
                .child(icon(Icon::GitBranch, 12.).tint_color(theme::muted()))
                .child(note(branch))
        }))
}

/// A path as its folder, which gives way first, and its name.
pub fn path_line(path: &str) -> View {
    let (directory, name) = match path.rsplit_once('/') {
        Some((directory, name)) => (format!("{directory}/"), name),
        None => (String::new(), path),
    };
    row()
        .flex_auto()
        .min_w_0()
        .overflow_hidden()
        .child(
            line(directory)
                .flex_shrink(1.)
                .text_sm()
                .text_color(theme::muted()),
        )
        .child(
            text(name.to_string())
                .flex_none()
                .number_of_lines(1)
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
}

fn file_card(win: Win, card: Card) -> impl IntoElement {
    let Card {
        outcome,
        file,
        expanded,
    } = card;
    let file = Rc::new(outcome.files[file].clone());
    let (shown, hidden) = visible_snippets(&file, expanded);
    let previewed = {
        let file = file.clone();
        computed(move || {
            win.get(|app| {
                let preview = app.tab().preview.as_ref()?;
                preview.shows_file(&file).then(|| preview.current_line())
            })
        })
    };
    let mut body = view().py_1();
    for (index, snippet) in shown.iter().enumerate() {
        if index > 0 {
            body = body.child(view().h(px(1.)).mx_3().my_1().bg(theme::border()));
        }
        let lines: Vec<&str> = snippet
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect();
        let tokens = highlight(&file.path, file.language, &lines);
        for (line, tokens) in snippet.lines.iter().zip(&tokens) {
            let code = code_line(&line.text, tokens, &line.highlights);
            body = body.child(code_row(win, &file, line, code, previewed));
        }
    }
    view().px_4().pb_3().child(
        view()
            .border_1()
            .border_color(theme::border())
            .rounded(theme::RADIUS_LARGE)
            .overflow_hidden()
            .child(card_header(win, &file, outcome.repos > 1))
            // A file found by its qualifiers alone has no lines.
            .children((!file.snippets.is_empty()).then_some(body))
            .children(card_footer(win, &file, expanded, hidden)),
    )
}

fn card_header(win: Win, file: &Rc<FileMatch>, multi_repo: bool) -> impl IntoElement {
    let (opened, copied, revealed) = (file.clone(), file.clone(), file.clone());
    let first_line = file.first_match_line().unwrap_or(1);
    row()
        .gap_2()
        .px_3()
        .py(px(4.))
        .bg(theme::secondary())
        .border_b_1()
        .border_color(theme::border())
        .child(if multi_repo {
            repo_chip(&file.repo).into_element()
        } else {
            icon(Icon::FileCode, 14.)
                .tint_color(theme::muted())
                .into_element()
        })
        .child(
            path_line(&file.path)
                .role(AccessibilityRole::Button)
                .label(format!("Preview {}", file.path))
                .cursor_pointer()
                .hover(|s| s.opacity(0.75))
                .on_press(move |event: &PressEvent| pick(win, &opened, first_line, event)),
        )
        .child(
            row()
                .gap_2()
                .min_w_0()
                .flex_shrink(1000.)
                .overflow_hidden()
                .children(file.language.map(|language| note(language).flex_none()))
                .children((file.matched_lines > 0).then(|| {
                    note(format::plural(file.matched_lines, "match", "matches")).flex_none()
                })),
        )
        .child(
            row()
                .flex_none()
                .child(icon_button(
                    Icon::Copy,
                    Scale::Small,
                    "Copy path",
                    move || {
                        let path = full_path(&copied.repo.root, &copied.path);
                        win.act(|app, cx| app.copy_path(&path.to_string_lossy(), cx))
                    },
                ))
                .child(icon_button(
                    Icon::FolderOpen,
                    Scale::Small,
                    "Reveal in file manager",
                    move || win.get(|app| app.reveal(&revealed.repo.root, &revealed.path)),
                )),
        )
}

/// Preview a line of a file, or open it in the editor right away.
fn pick(win: Win, file: &FileMatch, line: usize, event: &PressEvent) {
    win.act(|app, cx| {
        if secondary(event) {
            app.open_hit(&file.repo.root, &file.path, line, cx)
        } else {
            app.pick_hit(
                file.repo.clone(),
                file.path.clone(),
                file.language,
                line,
                cx,
            )
        }
    });
}

fn code_row(
    win: Win,
    file: &Rc<FileMatch>,
    line: &SnippetLine,
    code: Text,
    previewed: Memo<Option<usize>>,
) -> impl IntoElement {
    let number = line.number;
    let file = file.clone();
    view()
        .flex_row()
        .cursor_pointer()
        .hover(|s| s.bg(theme::accent()))
        .style_when(
            move || previewed.get() == Some(number),
            |s| s.bg(theme::previewed()),
        )
        .on_press(move |event: &PressEvent| pick(win, &file, number, event))
        .child(
            text(number.to_string())
                .flex_none()
                .w(px(LINE_NUMBER_WIDTH))
                .pr_3()
                .text_right()
                .font_family(theme::MONO)
                .text_size(theme::MONO_SIZE)
                .text_color(theme::muted()),
        )
        .child(
            code.flex_1()
                .min_w_0()
                .pr_3()
                .number_of_lines(1)
                .font_family(theme::MONO)
                .text_size(theme::MONO_SIZE)
                .opacity(if line.is_match { 1. } else { 0.65 }),
        )
}

fn card_footer(
    win: Win,
    file: &Rc<FileMatch>,
    expanded: bool,
    hidden: usize,
) -> Option<impl IntoElement> {
    let unkept = file.matched_lines - file.kept_lines();
    if hidden == 0 && !expanded && unkept == 0 {
        return None;
    }
    let more = (hidden > 0 || expanded).then(|| {
        let key = file_key(file);
        let label = if expanded {
            "Show fewer".to_string()
        } else if hidden == 1 {
            "Show 1 more match".to_string()
        } else {
            format!("Show {} more matches", format::count(hidden))
        };
        link_button(label, move || {
            let key = key.clone();
            win.act(|app, cx| app.toggle_expanded(key, cx))
        })
        .text_xs()
    });
    let left_out = (unkept > 0 && (expanded || hidden == 0)).then(|| {
        note(format!(
            "{} not shown",
            format::plural(unkept, "more match", "more matches")
        ))
    });
    Some(
        row()
            .gap_3()
            .px_3()
            .py_1()
            .border_t_1()
            .border_color(theme::border())
            .children(more)
            .children(left_out),
    )
}
