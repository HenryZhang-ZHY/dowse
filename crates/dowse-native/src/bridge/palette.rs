//! The command palette: every command of the window by name, with its
//! shortcut, plus the open tabs, the scope's tags, recent workspaces and the
//! query language's qualifiers, found by fuzzy matching as you type.

use std::path::PathBuf;
use std::rc::Rc;

use nsh_core::prelude::*;

use super::ask;
use super::search::{short_dir, tag_label};
use crate::components::ui::Icon;
use crate::entity::{App, Context, look};
use crate::state::app::SearchApp;
use crate::state::commands::Cmd;
use crate::state::table::ResultsView;
use crate::state::windows::Windows;
use dowse_core::app::fuzzy;
use dowse_core::engine::repo;
use dowse_core::engine::table::ExportFormat;
use dowse_core::engine::workspace;

/// Rows listed at most when something is typed.
const MAX_MATCHES: usize = 60;

/// Everything a window can be told to do, by name.
#[module]
pub struct Palette;

/// A command of the palette.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct PaletteRow {
    /// Names it in [`Palette::choose`].
    pub id: String,
    pub group: String,
    pub label: String,
    pub icon: Icon,
    pub shortcut: Option<String>,
    pub checked: bool,
}

#[module]
impl Palette {
    /// The commands to list for what is typed: all of them, in their groups,
    /// while that is nothing; otherwise those that match, the best first.
    pub fn list(window: u32, query: String, _cx: &mut ModuleCx) -> Vec<PaletteRow> {
        let commands = look(|cx| {
            let app = Windows::app(window as usize, cx)?;
            Some(commands(&app.read(cx), cx))
        })
        .unwrap_or_default();
        ranked(&commands, &query)
            .into_iter()
            .map(|index| {
                let command = &commands[index];
                PaletteRow {
                    id: command.id.clone(),
                    group: command.group.into(),
                    label: command.label.clone(),
                    icon: command.icon,
                    shortcut: command.shortcut.clone(),
                    checked: command.checked,
                }
            })
            .collect()
    }

    /// Closes the palette and runs a command of it.
    pub fn choose(window: u32, id: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            let command = commands(app, cx)
                .into_iter()
                .find(|command| command.id == id);
            app.close_dialog(cx);
            if let Some(command) = command {
                (command.run)(app, cx);
            }
        });
    }
}
type Run = Rc<dyn Fn(&mut SearchApp, &mut Context<SearchApp>)>;

struct PaletteCommand {
    /// Tells it from the others for as long as it is offered.
    id: String,
    group: &'static str,
    label: String,
    icon: Icon,
    shortcut: Option<String>,
    keywords: &'static [&'static str],
    checked: bool,
    run: Run,
}

fn command(
    group: &'static str,
    label: impl Into<String>,
    icon: Icon,
    run: impl Fn(&mut SearchApp, &mut Context<SearchApp>) + 'static,
) -> PaletteCommand {
    let label = label.into();
    PaletteCommand {
        id: format!("{group}/{label}"),
        group,
        label,
        icon,
        shortcut: None,
        keywords: &[],
        checked: false,
        run: Rc::new(run),
    }
}

/// A command that has a shortcut too.
fn keyed(group: &'static str, label: impl Into<String>, icon: Icon, cmd: Cmd) -> PaletteCommand {
    PaletteCommand {
        shortcut: cmd.shortcut(),
        ..command(group, label, icon, move |app, cx| cmd.run(app, cx))
    }
}

/// A command without one.
fn plain(group: &'static str, label: &'static str, icon: Icon, cmd: Cmd) -> PaletteCommand {
    command(group, label, icon, move |app, cx| cmd.run(app, cx))
}

impl PaletteCommand {
    fn id(mut self, id: String) -> Self {
        self.id = id;
        self
    }

    fn keywords(mut self, keywords: &'static [&'static str]) -> Self {
        self.keywords = keywords;
        self
    }

    fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// How well `query` matches the label, or less well a keyword or group.
    fn score(&self, query: &str) -> Option<i32> {
        let label = fuzzy::score(query, &self.label);
        let others = self
            .keywords
            .iter()
            .copied()
            .chain([self.group])
            .filter_map(|word| fuzzy::score(query, word))
            .max()
            .map(|score| score - 40);
        label.max(others)
    }
}

/// Everything the palette offers in this window right now.
fn commands(app: &SearchApp, cx: &App) -> Vec<PaletteCommand> {
    let mut commands = search_commands(app);
    commands.extend(result_commands(app));
    commands.extend(qualifiers());
    commands.extend(tab_commands(app));
    commands.extend(scope_commands(app, cx));
    commands.extend(workspace_commands(app, cx));
    commands.extend(view_commands(app));
    commands
}

fn search_commands(app: &SearchApp) -> Vec<PaletteCommand> {
    let tab = app.tab();
    vec![
        keyed("Search", "Focus Search Box", Icon::Search, Cmd::FocusSearch),
        keyed("Search", "Filter Paths", Icon::Funnel, Cmd::FocusPathFilter),
        keyed(
            "Search",
            "Match Case",
            Icon::CaseSensitive,
            Cmd::ToggleCaseSensitive,
        )
        .checked(tab.case_sensitive),
        keyed(
            "Search",
            "Match Whole Word",
            Icon::WholeWord,
            Cmd::ToggleWholeWord,
        )
        .checked(tab.whole_word),
        keyed(
            "Search",
            "Whole Query as Regular Expression",
            Icon::Regex,
            Cmd::ToggleRegex,
        )
        .keywords(&["regex"])
        .checked(tab.regex),
    ]
}

fn result_commands(app: &SearchApp) -> Vec<PaletteCommand> {
    let tab = app.tab();
    let (label, glyph) = match tab.view {
        ResultsView::Table => ("Show Results as Snippets", Icon::Rows3),
        ResultsView::Snippets => ("Show Results as Table", Icon::Table),
    };
    let mut commands = vec![
        keyed("Results", label, glyph, Cmd::ToggleResultsView)
            .keywords(&["view", "table", "snippets", "grid"]),
    ];
    for format in ExportFormat::ALL {
        let label = format!("Export Results as {}…", format.label());
        commands.push(if format == ExportFormat::Csv {
            keyed("Results", label, Icon::Download, Cmd::ExportResults).keywords(&["excel", "save"])
        } else {
            command("Results", label, Icon::Download, move |app, cx| {
                app.export_results(format, cx)
            })
            .keywords(&["save", "download", "file"])
        });
    }
    commands.extend([
        command("Results", "Copy Results as TSV", Icon::Copy, |app, cx| {
            app.copy_results(ExportFormat::Tsv, cx)
        })
        .keywords(&["clipboard", "spreadsheet", "excel"]),
        command(
            "Results",
            "Copy Results as Markdown",
            Icon::Copy,
            |app, cx| app.copy_results(ExportFormat::Markdown, cx),
        )
        .keywords(&["clipboard"]),
        keyed("Results", "Next Match", Icon::ChevronDown, Cmd::NextMatch),
        keyed(
            "Results",
            "Previous Match",
            Icon::ChevronUp,
            Cmd::PreviousMatch,
        ),
        keyed(
            "Results",
            "Preview Pane",
            Icon::PanelRight,
            Cmd::TogglePreview,
        )
        .checked(tab.preview_open)
        .keywords(&["show", "hide", "file"]),
    ]);
    if tab.preview_open {
        commands.push(keyed(
            "Results",
            "Close Preview",
            Icon::Close,
            Cmd::ClosePreview,
        ));
    }
    if !tab.facet_filter.is_empty() {
        commands.push(
            plain("Results", "Clear Filters", Icon::Funnel, Cmd::ClearFilters)
                .keywords(&["facets"]),
        );
    }
    commands
}

/// Qualifiers, added to the query, so the syntax is discoverable.
fn qualifiers() -> impl Iterator<Item = PaletteCommand> {
    [
        ("path:", "Files whose path matches"),
        ("-path:", "Files whose path doesn't match"),
        ("lang:", "Files in a language"),
        ("repo:", "Files from a repository"),
        ("branch:", "Repositories on a branch"),
        ("tag:", "Repositories with a tag"),
        ("content:", "Text that looks like a qualifier"),
        ("OR", "Either side matches"),
        ("NOT", "The next term doesn't match"),
    ]
    .into_iter()
    .map(|(text, detail)| {
        command(
            "Query",
            format!("{text}  {detail}"),
            Icon::TextSearch,
            move |app, cx| append_to_query(app, text, cx),
        )
        .keywords(&["syntax", "qualifier", "insert"])
    })
}

/// `value` with `text` as a new term at its end, ready for what follows it.
fn with_term(value: &str, text: &str) -> String {
    let gap = if value.is_empty() || value.ends_with(' ') {
        ""
    } else {
        " "
    };
    // An operator needs something after it.
    let end = if text.ends_with(':') { "" } else { " " };
    format!("{value}{gap}{text}{end}")
}

fn append_to_query(app: &mut SearchApp, text: &str, cx: &mut Context<SearchApp>) {
    let input = app.tab().search_input.clone();
    input.set(with_term(&input.value(), text));
    app.show_search(cx);
    app.run_search(true, cx);
}

fn tab_commands(app: &SearchApp) -> Vec<PaletteCommand> {
    let mut commands = vec![
        keyed("Tabs", "New Tab", Icon::Plus, Cmd::NewTab),
        keyed("Tabs", "Close Tab", Icon::Close, Cmd::CloseTab),
        keyed("Tabs", "Next Tab", Icon::ChevronRight, Cmd::NextTab),
        keyed("Tabs", "Previous Tab", Icon::ChevronLeft, Cmd::PreviousTab),
    ];
    for (index, other) in app.tabs.iter().enumerate() {
        if index != app.active_tab {
            commands.push(
                command(
                    "Tabs",
                    format!("Go to Tab: {}", other.label()),
                    Icon::Search,
                    move |app, cx| app.activate_tab(index, cx),
                )
                .id(format!("tab/{}", other.id))
                .keywords(&["switch"]),
            );
        }
    }
    commands
}

fn scope_commands(app: &SearchApp, cx: &App) -> Vec<PaletteCommand> {
    let repos = app.repo_views(cx);
    let mut commands: Vec<PaletteCommand> = repo::tag_catalog(repos.iter().map(|repo| &*repo.info))
        .into_iter()
        .flat_map(|(_, tags)| tags)
        .map(|(tag, _)| {
            let checked = app.scope.contains(&tag);
            let label = format!("Scope: {}", tag_label(&tag));
            command("Scope", label, Icon::Tag, move |app, cx| {
                app.toggle_scope_tag(&tag, cx)
            })
            .keywords(&["tag", "narrow"])
            .checked(checked)
        })
        .collect();
    if !app.scope.is_empty() {
        commands.push(
            plain("Scope", "Clear Scope", Icon::Tag, Cmd::ClearScope)
                .keywords(&["all repositories"]),
        );
    }
    commands
}

fn workspace_commands(app: &SearchApp, cx: &App) -> Vec<PaletteCommand> {
    let mut commands = vec![
        keyed(
            "Workspace",
            "Add Repositories…",
            Icon::FolderGit2,
            Cmd::AddRepository,
        )
        .keywords(&["folder", "open"]),
        PaletteCommand {
            shortcut: Cmd::ShowRepositories.shortcut(),
            ..plain(
                "Workspace",
                "Show Repositories",
                Icon::FolderGit2,
                Cmd::ManageRepositories,
            )
        }
        .keywords(&["tags", "settings"]),
        plain(
            "Workspace",
            "Clone from GitHub…",
            Icon::Github,
            Cmd::CloneFromGithub,
        )
        .keywords(&["gh", "download", "organization", "owner"]),
        plain(
            "Workspace",
            "Pull Repositories in Scope",
            Icon::CloudDownload,
            Cmd::PullScope,
        )
        .keywords(&["fetch", "sync", "update", "git"]),
        plain(
            "Workspace",
            "Show Background Tasks",
            Icon::ListChecks,
            Cmd::ShowTasks,
        )
        .keywords(&["clones", "pulls", "progress", "cancel"]),
        plain(
            "Workspace",
            "Repository Settings",
            Icon::Settings,
            Cmd::ShowSettings,
        )
        .keywords(&["index", "location", "tgrep", "explorer", "context menu"]),
        keyed(
            "Workspace",
            "Update Indexes in Scope",
            Icon::RefreshCw,
            Cmd::UpdateIndex,
        )
        .keywords(&["reindex", "refresh", "incremental"]),
        plain(
            "Workspace",
            "Rebuild Indexes in Scope from Scratch",
            Icon::RefreshCw,
            Cmd::RebuildIndexes,
        )
        .keywords(&["reindex", "full"]),
        keyed("Workspace", "New Window", Icon::AppWindow, Cmd::NewWindow),
        plain(
            "Workspace",
            "New Workspace",
            Icon::FilePlus,
            Cmd::NewWorkspace,
        ),
        keyed(
            "Workspace",
            "Open Workspace…",
            Icon::FolderOpen,
            Cmd::OpenWorkspace,
        ),
        keyed(
            "Workspace",
            "Save Workspace As…",
            Icon::Save,
            Cmd::SaveWorkspaceAs,
        ),
    ];
    for file in Windows::recent(cx) {
        if Some(&file) == app.workspace.as_ref() {
            continue;
        }
        let label = format!(
            "Open Recent: {}  ·  {}",
            workspace::name(&file),
            short_dir(&file)
        );
        let id = format!("recent/{}", file.display());
        let target: PathBuf = file;
        commands.push(
            command("Workspace", label, Icon::Layers, move |app, cx| {
                app.open_workspace_file(target.clone(), cx)
            })
            .id(id)
            .keywords(&["workspace"]),
        );
    }
    commands
}

fn view_commands(app: &SearchApp) -> Vec<PaletteCommand> {
    let mut commands = Vec::new();
    if app.can_go_back() {
        commands.push(
            keyed("View", "Back", Icon::ArrowLeft, Cmd::GoBack)
                .keywords(&["previous search", "history"]),
        );
    }
    if app.can_go_forward() {
        commands.push(
            keyed("View", "Forward", Icon::ArrowRight, Cmd::GoForward)
                .keywords(&["next search", "history"]),
        );
    }
    commands.extend([
        keyed(
            "View",
            "Filters Sidebar",
            Icon::PanelLeft,
            Cmd::ToggleSidebar,
        )
        .checked(app.sidebar_open)
        .keywords(&["facets", "show", "hide"]),
        plain("View", "About dowse", Icon::Info, Cmd::About).keywords(&["version"]),
        plain(
            "View",
            "Check for Updates…",
            Icon::Download,
            Cmd::CheckForUpdates,
        )
        .keywords(&["update", "upgrade", "version", "release", "install"]),
        keyed("View", "Developer Tools", Icon::Bug, Cmd::DevTools)
            .keywords(&["logs", "metrics", "debug", "devtools"]),
        plain(
            "View",
            "Toggle Light and Dark Theme",
            Icon::Moon,
            Cmd::ToggleTheme,
        )
        .keywords(&["dark mode", "appearance"]),
    ]);
    commands
}

/// The commands to list: all of them, in their groups, while nothing is
/// typed; otherwise those that match, the best first.
fn ranked(commands: &[PaletteCommand], query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..commands.len()).collect();
    }
    let mut scored: Vec<(i32, usize)> = commands
        .iter()
        .enumerate()
        .filter_map(|(index, command)| Some((command.score(query)?, index)))
        .collect();
    // Best first; equal scores keep the palette's order.
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(MAX_MATCHES)
        .map(|(_, index)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labelled(labels: &[(&'static str, &str)]) -> Vec<PaletteCommand> {
        labels
            .iter()
            .map(|(group, label)| command(group, *label, Icon::Search, |_, _| {}))
            .collect()
    }

    #[test]
    fn everything_is_listed_until_something_is_typed() {
        let commands = labelled(&[
            ("Tabs", "New Tab"),
            ("Tabs", "Close Tab"),
            ("View", "Theme"),
        ]);
        assert_eq!(ranked(&commands, " "), [0, 1, 2]);
    }

    #[test]
    fn a_query_lists_its_matches_best_first() {
        let commands = labelled(&[
            ("Results", "Next Match"),
            ("Tabs", "New Tab"),
            ("View", "Toggle Theme"),
        ]);
        assert_eq!(ranked(&commands, "nt"), [1, 0]);
        assert!(ranked(&commands, "zzz").is_empty());
    }

    #[test]
    fn a_groups_name_finds_its_commands() {
        let commands = labelled(&[("Tabs", "New Tab"), ("View", "Toggle Theme")]);
        assert_eq!(ranked(&commands, "view"), [1]);
    }

    #[test]
    fn a_qualifier_becomes_a_term_of_its_own() {
        assert_eq!(with_term("", "lang:"), "lang:");
        assert_eq!(with_term("parse", "lang:"), "parse lang:");
        assert_eq!(with_term("parse ", "OR"), "parse OR ");
    }
}
