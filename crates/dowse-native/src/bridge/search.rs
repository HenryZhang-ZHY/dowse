//! A search window: its title bar and menus, tabs, scope, facets, results,
//! preview, status bar and messages.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use nsh_core::access::file_url_path;
use nsh_core::prelude::*;

use super::{ask, view};
use crate::components::ui::Icon;
use crate::entity::{App, act, look};
use crate::state::app::{Dialog, Page, SearchApp};
use crate::state::commands::Cmd;
use crate::state::devtools;
use crate::state::hub::{IndexActivity, RepoView};
use crate::state::manager::Section;
use crate::state::preview::{Preview, PreviewState};
use crate::state::table::ResultsView;
use crate::state::tabs::SearchTab;
use crate::state::tasks::TaskHub;
use crate::state::toasts::Toasts;
use crate::state::updates::{Install, UpdateHub, progress_text};
use crate::state::windows::Windows;
use dowse_core::app::format;
use dowse_core::engine::facets::FacetKind;
use dowse_core::engine::repo::{self, BRANCH_GROUP};
use dowse_core::engine::table::ExportFormat;
use dowse_core::engine::tasks::{TaskKind, TaskState};
use dowse_core::engine::workspace;

/// A search window, by its number.
#[module]
pub struct Search;

/// Which of the pages fills the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum Body {
    /// There is nothing to search yet.
    #[default]
    Welcome,
    Search,
    Repositories,
}

/// A workspace opened lately.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct Recent {
    pub file: String,
    pub name: String,
    /// Where it is, shortened.
    pub folder: String,
}

/// What the title bar and the menus show.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct Chrome {
    pub title: String,
    pub body: Body,
    pub dialog: Option<Dialog>,
    pub workspace: String,
    /// The workspace has a file.
    pub saved: bool,
    /// The recent workspaces other than this one.
    pub recent: Vec<Recent>,
    /// The search page fills the window, so its panes can be shown.
    pub panes: bool,
    pub sidebar: bool,
    pub preview: bool,
    pub path_filter: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub table: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub back: String,
    pub forward: String,
    pub automatic_updates: bool,
    pub dark: bool,
}

/// A search tab.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct TabLook {
    pub id: u32,
    pub label: String,
    pub active: bool,
    pub searching: bool,
    /// Lines found, or files for a query of only qualifiers.
    pub count: Option<String>,
}

/// A repository tag.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct TagLook {
    pub tag: String,
    /// How it reads on a chip: `owner: alice`, `mirror`.
    pub label: String,
    /// The part after its group.
    pub value: String,
    pub repos: String,
    pub selected: bool,
}

/// The tags of one group.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct TagGroup {
    pub title: String,
    pub tags: Vec<TagLook>,
}

/// Which repositories are searched.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct ScopeLook {
    pub summary: String,
    /// The tags that narrow it.
    pub selected: Vec<TagLook>,
    pub groups: Vec<TagGroup>,
    /// `3 repositories`, those in scope.
    pub repositories: String,
}

/// A value the results can be narrowed to.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct FacetLook {
    pub value: String,
    pub label: String,
    pub count: String,
    /// What a screen reader says.
    pub spoken: String,
    pub chosen: bool,
}

/// The values of one facet.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct FacetSection {
    /// Names the facet in requests.
    pub kind: u32,
    pub title: String,
    pub values: Vec<FacetLook>,
    /// `+12 more`, those left out.
    pub more: Option<String>,
    pub narrowed: bool,
}

/// The results' facets; without results there are none to show.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct FacetsLook {
    pub known: bool,
    pub sections: Vec<FacetSection>,
}

/// What the results' place shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum Shown {
    #[default]
    Tips,
    Searching,
    QueryError,
    NothingInScope,
    NoMatches,
    /// None pass the facets chosen.
    NoneLeft,
    Table,
    Snippets,
}

/// The results, but for the matching lines themselves.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct ResultsLook {
    pub shown: Shown,
    /// The query's error, or how many repositories the scope leaves out.
    pub detail: String,
    pub searching: bool,
    pub summary: String,
    pub found: bool,
    pub view: ResultsView,
}

/// How far the previewed file is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum Loading {
    #[default]
    Loading,
    Failed,
    Ready,
}

/// The previewed file, but for its text.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct PreviewLook {
    /// A file is previewed.
    pub shown: bool,
    pub repository: String,
    pub branch: Option<String>,
    pub path: String,
    pub state: Loading,
    pub error: String,
    pub line: u32,
    /// Which match the cursor is on, unless the file has none.
    pub position: Option<String>,
}

/// What the status bar says of an update.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct UpdateNote {
    /// None while it is being installed.
    pub icon: Option<Icon>,
    pub text: String,
    pub problem: bool,
    pub tip: String,
}

/// The bar along the bottom.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct StatusLook {
    pub repositories: String,
    pub update: Option<UpdateNote>,
    pub tasks: Option<String>,
    pub indexing: Option<String>,
    pub problems: Option<String>,
    pub changed: Option<String>,
    pub can_index: bool,
    /// There are repositories.
    pub any: bool,
}

/// A message over the window for a few seconds.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct ToastLook {
    pub id: u32,
    pub error: bool,
    pub text: String,
}

#[module]
impl Search {
    /// The title bar and the menus.
    pub fn chrome(window: u32, _cx: &mut ModuleCx) -> Memo<Chrome> {
        view(window, chrome)
    }

    /// The search tabs, in order.
    pub fn tabs(window: u32, _cx: &mut ModuleCx) -> Memo<Vec<TabLook>> {
        view(window, tabs)
    }

    /// Which repositories are searched.
    pub fn scope(window: u32, _cx: &mut ModuleCx) -> Memo<ScopeLook> {
        view(window, scope)
    }

    /// The facets that narrow the results.
    pub fn facets(window: u32, _cx: &mut ModuleCx) -> Memo<FacetsLook> {
        view(window, facets)
    }

    /// The results, but for the matching lines themselves.
    pub fn results(window: u32, _cx: &mut ModuleCx) -> Memo<ResultsLook> {
        view(window, results)
    }

    /// The previewed file, but for its text.
    pub fn preview(window: u32, _cx: &mut ModuleCx) -> Memo<PreviewLook> {
        view(window, |app, _| preview(app))
    }

    /// The bar along the bottom.
    pub fn status(window: u32, _cx: &mut ModuleCx) -> Memo<StatusLook> {
        view(window, status)
    }

    /// The messages shown, oldest first; window 0 is the developer tools.
    pub fn toasts(window: u32, _cx: &mut ModuleCx) -> Memo<Vec<ToastLook>> {
        super::kept(move || {
            look(|cx| {
                let Some(toasts) = toasts_of(window, cx) else {
                    return Vec::new();
                };
                let toasts = toasts.read(cx);
                let shown = toasts.shown().iter();
                shown
                    .map(|toast| ToastLook {
                        id: toast.id as u32,
                        error: toast.error,
                        text: toast.text.clone(),
                    })
                    .collect()
            })
        })
    }

    /// Takes a message away.
    pub fn dismiss(window: u32, toast: u32, _cx: &mut ModuleCx) {
        act(|cx| {
            if let Some(toasts) = toasts_of(window, cx) {
                toasts.update(cx, |toasts, cx| toasts.dismiss(toast.into(), cx));
            }
        });
    }

    /// Runs a command.
    pub fn run(window: u32, command: Cmd, _cx: &mut ModuleCx) {
        ask(window, |app, cx| command.run(app, cx));
    }

    /// Runs a command its keys asked for. A dialog keeps the keyboard to
    /// itself.
    pub fn press(window: u32, command: Cmd, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            if app.dialog.is_none() {
                command.run(app, cx);
            }
        });
    }

    /// The window has the focus.
    pub fn activated(window: u32, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.activated(cx));
    }

    /// Closes the window, once what is unsaved in it is settled.
    pub fn close(window: u32, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            if app.should_close(cx) {
                app.close_window(cx);
            }
        });
    }

    /// Takes the folders and workspace files dropped on the window.
    pub fn drop_files(window: u32, uris: Vec<String>, _cx: &mut ModuleCx) {
        let paths: Vec<PathBuf> = uris.iter().filter_map(|uri| file_url_path(uri)).collect();
        ask(window, |app, cx| app.drop_paths(&paths, cx));
    }

    /// Opens a workspace file here, or where it is open already.
    pub fn open_workspace(window: u32, file: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.open_workspace_file(file.into(), cx));
    }

    /// Shows the tab.
    pub fn activate_tab(window: u32, tab: u32, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            if let Some(index) = tab_index(app, tab) {
                app.activate_tab(index, cx);
            }
        });
    }

    /// Closes the tab.
    pub fn close_tab(window: u32, tab: u32, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            if let Some(index) = tab_index(app, tab) {
                app.close_tab(index, cx);
            }
        });
    }

    /// Narrows the scope by a tag, or no longer.
    pub fn toggle_tag(window: u32, tag: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.toggle_scope_tag(&tag, cx));
    }

    /// Narrows the results to a facet's value, or no longer.
    pub fn toggle_facet(window: u32, kind: u32, value: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            if let Some(kind) = facet_kind(app, kind) {
                app.toggle_facet(kind, value, cx);
            }
        });
    }

    /// Widens the results to all of a facet's values.
    pub fn clear_facet(window: u32, kind: u32, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            if let Some(kind) = facet_kind(app, kind) {
                app.clear_facet(&kind, cx);
            }
        });
    }

    /// Shows the results as snippets or as a table.
    pub fn set_view(window: u32, view: ResultsView, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.set_view(view, cx));
    }

    /// The formats results can be saved in.
    pub fn export_formats() -> Vec<String> {
        let formats = ExportFormat::ALL.iter();
        formats.map(|format| format.label().to_string()).collect()
    }

    /// Saves the matching lines in a format of [`Self::export_formats`].
    pub fn export_results(window: u32, format: String, _cx: &mut ModuleCx) {
        if let Some(format) = export_format(&format) {
            ask(window, |app, cx| app.export_results(format, cx));
        }
    }

    /// Copies the matching lines in a format of [`Self::export_formats`].
    pub fn copy_results(window: u32, format: String, _cx: &mut ModuleCx) {
        if let Some(format) = export_format(&format) {
            ask(window, |app, cx| app.copy_results(format, cx));
        }
    }

    /// Shows a section of the repositories page.
    pub fn show_section(window: u32, section: Section, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.show_section(section, cx));
    }
}

fn toasts_of(window: u32, cx: &App) -> Option<crate::entity::Entity<Toasts>> {
    match window {
        0 => devtools::current(cx).map(|tools| tools.read(cx).toasts.clone()),
        window => Windows::app(window as usize, cx).map(|app| app.read(cx).toasts.clone()),
    }
}

fn tab_index(app: &SearchApp, id: u32) -> Option<usize> {
    app.tabs.iter().position(|tab| tab.id == id as usize)
}

fn export_format(label: &str) -> Option<ExportFormat> {
    ExportFormat::ALL
        .into_iter()
        .find(|format| format.label() == label)
}

/// The folder holding `file`, shortened to its last two parts.
pub fn short_dir(file: &Path) -> String {
    let Some(dir) = file.parent() else {
        return String::new();
    };
    let parts: Vec<_> = dir.components().collect();
    if parts.len() <= 3 {
        return dir.display().to_string();
    }
    let tail: PathBuf = parts[parts.len() - 2..].iter().collect();
    format!("…{MAIN_SEPARATOR}{}", tail.display())
}

fn chrome(app: &SearchApp, cx: &App) -> Chrome {
    let tab = app.tab();
    let body = match app.page {
        Page::Repositories => Body::Repositories,
        Page::Search if app.members.is_empty() => Body::Welcome,
        Page::Search => Body::Search,
    };
    let recent = Windows::recent(cx)
        .into_iter()
        .filter(|file| Some(file) != app.workspace.as_ref())
        .map(|file| Recent {
            name: workspace::name(&file),
            folder: short_dir(&file),
            file: file.to_string_lossy().into_owned(),
        });
    Chrome {
        title: app.title(),
        body,
        dialog: app.dialog,
        workspace: app.workspace_name(),
        saved: app.workspace.is_some(),
        recent: recent.collect(),
        panes: body == Body::Search,
        sidebar: app.sidebar_open,
        preview: tab.preview_open,
        path_filter: app.path_filter_shown(),
        case_sensitive: tab.case_sensitive,
        whole_word: tab.whole_word,
        regex: tab.regex,
        table: tab.view == ResultsView::Table,
        can_go_back: app.can_go_back(),
        can_go_forward: app.can_go_forward(),
        back: app.back_tooltip().to_string(),
        forward: app.forward_tooltip().to_string(),
        automatic_updates: UpdateHub::automatic(cx),
        dark: dark(),
    }
}

fn tabs(app: &SearchApp, _: &App) -> Vec<TabLook> {
    let found = |tab: &SearchTab| {
        let outcome = &tab.results.as_ref().filter(|_| !tab.searching)?.outcome;
        Some(format::count(if outcome.matched_lines > 0 {
            outcome.matched_lines
        } else {
            outcome.files.len()
        }))
    };
    let tabs = app.tabs.iter().enumerate();
    tabs.map(|(index, tab)| TabLook {
        id: tab.id as u32,
        label: tab.label(),
        active: index == app.active_tab,
        searching: tab.searching,
        count: found(tab),
    })
    .collect()
}

/// How a tag reads on a chip: `owner: alice`, `branch: main`, `mirror`.
pub fn tag_label(tag: &str) -> String {
    match repo::tag_group(tag) {
        "" => tag.to_string(),
        group => format!("{group}: {}", tag_value(tag)),
    }
}

/// The part of a tag after its group key.
fn tag_value(tag: &str) -> &str {
    match repo::tag_group(tag) {
        "" => tag,
        group => &tag[group.len() + 1..],
    }
}

fn scope(app: &SearchApp, cx: &App) -> ScopeLook {
    let repos = app.repo_views(cx);
    let in_scope = app.in_scope(&repos).count();
    let total = format::plural(repos.len(), "repository", "repositories");
    let tag = |tag: &str, count: usize| TagLook {
        tag: tag.to_string(),
        label: tag_label(tag),
        value: tag_value(tag).to_string(),
        repos: format::plural(count, "repo", "repos"),
        selected: app.scope.contains(tag),
    };
    let groups = repo::tag_catalog(repos.iter().map(|repo| &*repo.info)).into_iter();
    ScopeLook {
        summary: if app.scope.is_empty() {
            format!("Searching all {total}")
        } else {
            format!("Searching {in_scope} of {total}")
        },
        selected: app.scope.tags().map(|name| tag(name, 0)).collect(),
        groups: groups
            .map(|(group, tags)| TagGroup {
                title: match group.as_str() {
                    "" => "Tags".into(),
                    BRANCH_GROUP => "Branch".into(),
                    _ => FacetKind::Tags(group).title(),
                },
                tags: tags.iter().map(|(name, count)| tag(name, *count)).collect(),
            })
            .collect(),
        repositories: format::plural(in_scope, "repository", "repositories"),
    }
}

/// Facet values listed per section.
const FACET_ROWS: usize = 30;

fn facet_kind(app: &SearchApp, index: u32) -> Option<FacetKind> {
    let results = app.tab().results.as_ref()?;
    let (kind, _) = results.facets.sections.get(index as usize)?;
    Some(kind.clone())
}

fn facets(app: &SearchApp, _: &App) -> FacetsLook {
    let tab = app.tab();
    let Some(results) = &tab.results else {
        return FacetsLook::default();
    };
    let sections = results.facets.sections.iter().enumerate();
    let sections =
        sections
            .filter(|(_, (_, values))| !values.is_empty())
            .map(|(index, (kind, values))| {
                let chosen = tab.facet_filter.get(kind);
                let hidden = values.len().saturating_sub(FACET_ROWS);
                FacetSection {
                    kind: index as u32,
                    title: kind.title(),
                    values: values
                        .iter()
                        .take(FACET_ROWS)
                        .map(|(value, count)| {
                            let label = kind.display(value).to_string();
                            FacetLook {
                                spoken: format!("{label}, {count}"),
                                count: format::count(*count),
                                chosen: chosen == Some(value.as_str()),
                                value: value.clone(),
                                label,
                            }
                        })
                        .collect(),
                    more: (hidden > 0).then(|| format!("+{} more", format::count(hidden))),
                    narrowed: chosen.is_some(),
                }
            });
    FacetsLook {
        known: true,
        sections: sections.collect(),
    }
}

fn results(app: &SearchApp, cx: &App) -> ResultsLook {
    let tab = app.tab();
    let (shown, detail) = shown(app, cx);
    ResultsLook {
        shown,
        detail,
        searching: tab.searching,
        summary: summary(tab),
        found: tab.results.is_some(),
        view: tab.view,
    }
}

fn shown(app: &SearchApp, cx: &App) -> (Shown, String) {
    let tab = app.tab();
    if let Some(error) = &tab.query_error {
        return (Shown::QueryError, error.clone());
    }
    let repos = app.repo_views(cx);
    if app.in_scope(&repos).next().is_none() {
        let total = format::plural(repos.len(), "repository", "repositories");
        return (Shown::NothingInScope, total);
    }
    let shown = match &tab.results {
        None if tab.searching => Shown::Searching,
        None => Shown::Tips,
        Some(results) if results.visible.is_empty() => {
            if tab.facet_filter.is_empty() {
                Shown::NoMatches
            } else {
                Shown::NoneLeft
            }
        }
        Some(_) if tab.view == ResultsView::Table && tab.table.is_some() => Shown::Table,
        Some(_) => Shown::Snippets,
    };
    (shown, String::new())
}

fn summary(tab: &SearchTab) -> String {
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
        let files = outcome.files.iter();
        let mut ids: Vec<&str> = files.map(|file| file.repo.id.as_str()).collect();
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

fn preview(app: &SearchApp) -> PreviewLook {
    let Some(preview) = &app.tab().preview else {
        return PreviewLook::default();
    };
    let (state, error) = match &preview.state {
        PreviewState::Loading => (Loading::Loading, String::new()),
        PreviewState::Failed(error) => (Loading::Failed, error.clone()),
        PreviewState::Ready(_) => (Loading::Ready, String::new()),
    };
    PreviewLook {
        shown: true,
        repository: preview.repo.name.clone(),
        branch: preview.repo.branch.clone(),
        path: preview.path.clone(),
        state,
        error,
        line: preview.current_line() as u32,
        position: position(preview),
    }
}

/// Which match the cursor is on.
fn position(preview: &Preview) -> Option<String> {
    let loaded = preview.loaded()?;
    let total = loaded.matches.len();
    if total == 0 {
        return None;
    }
    Some(match loaded.match_ordinal(preview.current_offset()) {
        Some(ordinal) => format!("{ordinal} of {}", format::count(total)),
        None => format::plural(total, "match", "matches"),
    })
}

fn status(app: &SearchApp, cx: &App) -> StatusLook {
    let repos = app.repo_views(cx);
    let in_scope: Vec<&RepoView> = app.in_scope(&repos).collect();
    let failed = repos
        .iter()
        .filter(|repo| {
            matches!(
                repo.activity,
                IndexActivity::Failed(_) | IndexActivity::Missing
            )
        })
        .count();
    let changed: usize = in_scope.iter().map(|repo| repo.changed_files).sum();
    StatusLook {
        repositories: match repos.len() {
            0 => "No repositories yet".into(),
            total => format!(
                "{} · {} in scope",
                format::plural(total, "repository", "repositories"),
                in_scope.len()
            ),
        },
        update: update(cx),
        tasks: tasks(cx),
        indexing: indexing(&repos),
        problems: (failed > 0).then(|| {
            format!(
                "{} need attention",
                format::plural(failed, "repository", "repositories")
            )
        }),
        changed: (changed > 0).then(|| {
            format!(
                "{} changed since indexing",
                format::plural(changed, "file", "files")
            )
        }),
        can_index: !in_scope.is_empty(),
        any: !repos.is_empty(),
    }
}

fn indexing(repos: &[RepoView]) -> Option<String> {
    let count = |activity| {
        repos
            .iter()
            .filter(|repo| repo.activity == activity)
            .count()
    };
    let queued = count(IndexActivity::Queued);
    let loading = count(IndexActivity::Loading);
    let building = repos
        .iter()
        .find(|repo| repo.activity == IndexActivity::Building);
    match building {
        Some(repo) if queued > 0 => Some(format!("Indexing {} ({queued} queued)…", repo.info.name)),
        Some(repo) => Some(format!("Indexing {}…", repo.info.name)),
        None if loading > 0 => Some(format!(
            "Loading {}…",
            format::plural(loading, "index", "indexes")
        )),
        None => None,
    }
}

/// The clones and pulls running, in a few words.
fn tasks(cx: &App) -> Option<String> {
    let infos = TaskHub::global(cx).read(cx).infos();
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

fn update(cx: &App) -> Option<UpdateNote> {
    let hub = UpdateHub::global(cx);
    let hub = hub.read(cx);
    let (icon, text, tip) = match hub.install_state() {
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
        icon,
        text,
        problem: matches!(hub.install_state(), Install::Failed(_)),
        tip: tip.into(),
    })
}
