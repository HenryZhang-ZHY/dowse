//! A search window: its title bar and menus, tabs, scope, facets, results,
//! preview, status bar and messages.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use nsh_core::access::file_url_path;
use nsh_core::prelude::*;

use super::{ask, view};
use crate::components::ui::Icon;
use crate::state::app::{Dialog, Page, SearchApp};
use crate::state::commands::Cmd;
use crate::state::hub::{IndexActivity, RepoView};
use crate::state::manager::Section;
use crate::state::preview::{Preview, PreviewState};
use crate::state::table::ResultsView;
use crate::state::tabs::SearchTab;
use crate::state::toasts::Toasts;
use crate::state::updates::{Install, progress_text};
use crate::state::work::act;
use crate::state::{self, devtools, windows};
use dowse_core::app::format;
use dowse_core::engine::facets::{FacetFilter, FacetKind};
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
pub enum FileState {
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
    pub state: FileState,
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
        view(window, preview)
    }

    /// The bar along the bottom.
    pub fn status(window: u32, _cx: &mut ModuleCx) -> Memo<StatusLook> {
        view(window, status)
    }

    /// The messages shown, oldest first; window 0 is the developer tools.
    pub fn toasts(window: u32, _cx: &mut ModuleCx) -> Memo<Vec<ToastLook>> {
        super::kept(move || {
            let shown = toasts_of(window).map(|toasts| toasts.shown.get());
            let shown = shown.unwrap_or_default().into_iter();
            shown
                .map(|toast| ToastLook {
                    id: toast.id as u32,
                    error: toast.error,
                    text: toast.text,
                })
                .collect()
        })
    }

    /// Takes a message away.
    pub fn dismiss(window: u32, toast: u32, _cx: &mut ModuleCx) {
        act(|| {
            if let Some(toasts) = toasts_of(window) {
                toasts.dismiss(toast.into());
            }
        });
    }

    /// Runs a command.
    pub fn run(window: u32, command: Cmd, _cx: &mut ModuleCx) {
        ask(window, |app| command.run(app));
    }

    /// Runs a command its keys asked for. A dialog keeps the keyboard to
    /// itself.
    pub fn press(window: u32, command: Cmd, _cx: &mut ModuleCx) {
        ask(window, |app| {
            if app.dialog.get().is_none() {
                command.run(app);
            }
        });
    }

    /// The window has the focus.
    pub fn activated(window: u32, _cx: &mut ModuleCx) {
        ask(window, |app| app.activated());
    }

    /// Closes the window, once what is unsaved in it is settled.
    pub fn close(window: u32, _cx: &mut ModuleCx) {
        ask(window, |app| {
            if app.should_close() {
                app.close_window();
            }
        });
    }

    /// Takes the folders and workspace files dropped on the window.
    pub fn drop_files(window: u32, uris: Vec<String>, _cx: &mut ModuleCx) {
        let paths: Vec<PathBuf> = uris.iter().filter_map(|uri| file_url_path(uri)).collect();
        ask(window, |app| app.drop_paths(&paths));
    }

    /// Opens a workspace file here, or where it is open already.
    pub fn open_workspace(window: u32, file: String, _cx: &mut ModuleCx) {
        ask(window, |app| app.open_workspace_file(file.into()));
    }

    /// Shows the tab.
    pub fn activate_tab(window: u32, tab: u32, _cx: &mut ModuleCx) {
        ask(window, |app| {
            if let Some(index) = tab_index(app, tab) {
                app.activate_tab(index);
            }
        });
    }

    /// Closes the tab.
    pub fn close_tab(window: u32, tab: u32, _cx: &mut ModuleCx) {
        ask(window, |app| {
            if let Some(index) = tab_index(app, tab) {
                app.close_tab(index);
            }
        });
    }

    /// Narrows the scope by a tag, or no longer.
    pub fn toggle_tag(window: u32, tag: String, _cx: &mut ModuleCx) {
        ask(window, |app| app.toggle_scope_tag(&tag));
    }

    /// Narrows the results to a facet's value, or no longer.
    pub fn toggle_facet(window: u32, kind: u32, value: String, _cx: &mut ModuleCx) {
        ask(window, |app| {
            if let Some(kind) = facet_kind(app, kind) {
                app.toggle_facet(kind, value);
            }
        });
    }

    /// Widens the results to all of a facet's values.
    pub fn clear_facet(window: u32, kind: u32, _cx: &mut ModuleCx) {
        ask(window, |app| {
            if let Some(kind) = facet_kind(app, kind) {
                app.clear_facet(&kind);
            }
        });
    }

    /// Shows the results as snippets or as a table.
    pub fn set_view(window: u32, view: ResultsView, _cx: &mut ModuleCx) {
        ask(window, |app| app.set_view(view));
    }

    /// The formats results can be saved in.
    pub fn export_formats() -> Vec<String> {
        let formats = ExportFormat::ALL.iter();
        formats.map(|format| format.label().to_string()).collect()
    }

    /// Saves the matching lines in a format of [`Self::export_formats`].
    pub fn export_results(window: u32, format: String, _cx: &mut ModuleCx) {
        if let Some(format) = export_format(&format) {
            ask(window, |app| app.export_results(format));
        }
    }

    /// Copies the matching lines in a format of [`Self::export_formats`].
    pub fn copy_results(window: u32, format: String, _cx: &mut ModuleCx) {
        if let Some(format) = export_format(&format) {
            ask(window, |app| app.copy_results(format));
        }
    }

    /// Shows a section of the repositories page.
    pub fn show_section(window: u32, section: Section, _cx: &mut ModuleCx) {
        ask(window, |app| app.show_section(section));
    }
}

fn toasts_of(window: u32) -> Option<Toasts> {
    match window {
        0 => devtools().current().map(|tools| tools.toasts),
        window => windows().app(window as usize).map(|app| app.toasts),
    }
}

fn tab_index(app: SearchApp, id: u32) -> Option<usize> {
    app.tabs
        .with(|tabs| tabs.iter().position(|tab| tab.id == id as usize))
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

fn chrome(app: SearchApp) -> Chrome {
    let tab = app.tab();
    let body = match app.page.get() {
        Page::Repositories => Body::Repositories,
        Page::Search if app.members.with(Vec::is_empty) => Body::Welcome,
        Page::Search => Body::Search,
    };
    let workspace = app.workspace.get();
    let recent = windows()
        .recent()
        .into_iter()
        .filter(|file| Some(file) != workspace.as_ref())
        .map(|file| Recent {
            name: workspace::name(&file),
            folder: short_dir(&file),
            file: file.to_string_lossy().into_owned(),
        });
    Chrome {
        title: app.title(),
        body,
        dialog: app.dialog.get(),
        workspace: app.workspace_name(),
        saved: workspace.is_some(),
        recent: recent.collect(),
        panes: body == Body::Search,
        sidebar: app.sidebar_open.get(),
        preview: tab.preview_open.get(),
        path_filter: app.path_filter_shown(),
        case_sensitive: tab.case_sensitive.get(),
        whole_word: tab.whole_word.get(),
        regex: tab.regex.get(),
        table: tab.view.get() == ResultsView::Table,
        can_go_back: app.can_go_back(),
        can_go_forward: app.can_go_forward(),
        back: app.back_tooltip().to_string(),
        forward: app.forward_tooltip().to_string(),
        automatic_updates: state::updates().automatic(),
        dark: dark(),
    }
}

fn tabs(app: SearchApp) -> Vec<TabLook> {
    let found = |tab: SearchTab| {
        if tab.searching.get() {
            return None;
        }
        let results = tab.results.get()?;
        let outcome = results.outcome();
        Some(format::count(if outcome.matched_lines > 0 {
            outcome.matched_lines
        } else {
            outcome.files.len()
        }))
    };
    let active = app.tab();
    let tabs = app.tabs.get().into_iter();
    tabs.map(|tab| TabLook {
        id: tab.id as u32,
        label: tab.label(),
        active: tab == active,
        searching: tab.searching.get(),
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

fn scope(app: SearchApp) -> ScopeLook {
    let repos = app.repo_views();
    let in_scope = app.views_in_scope().len();
    let total = format::plural(repos.len(), "repository", "repositories");
    let scope = app.scope.get();
    let tag = |tag: &str, count: usize| TagLook {
        tag: tag.to_string(),
        label: tag_label(tag),
        value: tag_value(tag).to_string(),
        repos: format::plural(count, "repo", "repos"),
        selected: scope.contains(tag),
    };
    let groups = repo::tag_catalog(repos.iter().map(|repo| &*repo.info)).into_iter();
    ScopeLook {
        summary: if scope.is_empty() {
            format!("Searching all {total}")
        } else {
            format!("Searching {in_scope} of {total}")
        },
        selected: scope.tags().map(|name| tag(name, 0)).collect(),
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

fn facet_kind(app: SearchApp, index: u32) -> Option<FacetKind> {
    let results = app.tab().results.get()?;
    let (kind, _) = results.facets.sections.get(index as usize)?;
    Some(kind.clone())
}

fn facets(app: SearchApp) -> FacetsLook {
    let tab = app.tab();
    let Some(results) = tab.results.get() else {
        return FacetsLook::default();
    };
    let filter = tab.facet_filter.get();
    let sections = results.facets.sections.iter().enumerate();
    let sections =
        sections
            .filter(|(_, (_, values))| !values.is_empty())
            .map(|(index, (kind, values))| {
                let chosen = filter.get(kind);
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

fn results(app: SearchApp) -> ResultsLook {
    let tab = app.tab();
    let (shown, detail) = shown(app);
    ResultsLook {
        shown,
        detail,
        searching: tab.searching.get(),
        summary: summary(tab),
        found: tab.results.with(Option::is_some),
        view: tab.view.get(),
    }
}

fn shown(app: SearchApp) -> (Shown, String) {
    let tab = app.tab();
    if let Some(error) = tab.query_error.get() {
        return (Shown::QueryError, error);
    }
    if app.views_in_scope().is_empty() {
        let total = app.members.with(Vec::len);
        let total = format::plural(total, "repository", "repositories");
        return (Shown::NothingInScope, total);
    }
    let shown = match tab.results.get() {
        None if tab.searching.get() => Shown::Searching,
        None => Shown::Tips,
        Some(results) if results.visible.is_empty() => {
            if tab.facet_filter.with(FacetFilter::is_empty) {
                Shown::NoMatches
            } else {
                Shown::NoneLeft
            }
        }
        Some(_) if tab.view.get() == ResultsView::Table => Shown::Table,
        Some(_) => Shown::Snippets,
    };
    (shown, String::new())
}

fn summary(tab: SearchTab) -> String {
    let Some(results) = tab.results.get() else {
        return if tab.searching.get() {
            "Searching…".into()
        } else {
            String::new()
        };
    };
    let outcome = results.outcome();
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
    if tab.searching.get() {
        parts.push("some repositories are still loading".into());
    }
    if outcome.truncated {
        parts.push("result limit reached, refine the query".into());
    }
    parts.join(" · ")
}

fn preview(app: SearchApp) -> PreviewLook {
    let preview = app.tab().preview;
    let Some(file) = preview.file.get() else {
        return PreviewLook::default();
    };
    let (state, error) = match preview.state.get() {
        PreviewState::Loading => (FileState::Loading, String::new()),
        PreviewState::Failed(error) => (FileState::Failed, error),
        PreviewState::Ready(_) => (FileState::Ready, String::new()),
    };
    PreviewLook {
        shown: true,
        repository: file.repo.name.clone(),
        branch: file.repo.branch.clone(),
        path: file.path,
        state,
        error,
        line: preview.current_line() as u32,
        position: position(preview),
    }
}

/// Which match the cursor is on.
fn position(preview: Preview) -> Option<String> {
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

fn status(app: SearchApp) -> StatusLook {
    let repos = app.repo_views();
    let in_scope = app.views_in_scope();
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
        update: update(),
        tasks: tasks(),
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
fn tasks() -> Option<String> {
    let infos = state::tasks().infos();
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

fn update() -> Option<UpdateNote> {
    let hub = state::updates();
    let install = hub.install_state();
    let problem = matches!(install, Install::Failed(_));
    let (icon, text, tip) = match install {
        Install::Running(progress) => (
            None,
            format!("Updating dowse… {}", progress_text(&progress)),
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
        problem,
        tip: tip.into(),
    })
}
