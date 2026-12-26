//! The command palette: every command of the window by name, with its
//! shortcut, plus the open tabs, the scope's tags, recent workspaces and the
//! query language's qualifiers, found by fuzzy matching as you type.

use std::path::PathBuf;
use std::rc::Rc;

use nsh_base::{CommandEntry, CommandItem, command as command_list};
use nsh_core::prelude::*;

use super::Win;
use super::commands::Cmd;
use super::main_menu::{short_dir, toggle_appearance};
use super::scope::tag_label;
use crate::entity::{App, Context};
use crate::state::app::{Dialog, Page, SearchApp};
use crate::state::hub::IndexJob;
use crate::state::manager::Section;
use crate::state::table::ResultsView;
use crate::state::windows::Windows;
use crate::ui::*;
use dowse::app::fuzzy;
use dowse::engine::repo;
use dowse::engine::table::ExportFormat;
use dowse::engine::workspace;

/// Rows listed at most when something is typed.
const MAX_MATCHES: usize = 60;

type Run = Rc<dyn Fn(&mut SearchApp, &mut Context<SearchApp>)>;

struct PaletteCommand {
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
    PaletteCommand {
        group,
        label: label.into(),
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

impl PaletteCommand {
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
            command("Results", "Clear Filters", Icon::Funnel, |app, cx| {
                let tab = app.tab_mut();
                tab.facet_filter = Default::default();
                tab.refresh_visible();
                app.show_table_if_wanted(cx);
                cx.notify();
            })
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
            command("Scope", "Clear Scope", Icon::Tag, |app, cx| {
                app.clear_scope(cx)
            })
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
            ..command(
                "Workspace",
                "Show Repositories",
                Icon::FolderGit2,
                |app, cx| app.show_page(Page::Repositories, cx),
            )
        }
        .keywords(&["tags", "settings"]),
        command(
            "Workspace",
            "Clone from GitHub…",
            Icon::Github,
            |app, cx| app.open_section(Section::GitHub, cx),
        )
        .keywords(&["gh", "download", "organization", "owner"]),
        command(
            "Workspace",
            "Pull Repositories in Scope",
            Icon::CloudDownload,
            |app, cx| app.pull_scope(cx),
        )
        .keywords(&["fetch", "sync", "update", "git"]),
        command(
            "Workspace",
            "Show Background Tasks",
            Icon::ListChecks,
            |app, cx| app.open_section(Section::Tasks, cx),
        )
        .keywords(&["clones", "pulls", "progress", "cancel"]),
        command(
            "Workspace",
            "Repository Settings",
            Icon::Settings,
            |app, cx| app.open_section(Section::Settings, cx),
        )
        .keywords(&["index", "location", "tgrep", "explorer", "context menu"]),
        keyed(
            "Workspace",
            "Update Indexes in Scope",
            Icon::RefreshCw,
            Cmd::UpdateIndex,
        )
        .keywords(&["reindex", "refresh", "incremental"]),
        command(
            "Workspace",
            "Rebuild Indexes in Scope from Scratch",
            Icon::RefreshCw,
            |app, cx| app.queue_scope_indexes(IndexJob::Rebuild, cx),
        )
        .keywords(&["reindex", "full"]),
        keyed("Workspace", "New Window", Icon::AppWindow, Cmd::NewWindow),
        command("Workspace", "New Workspace", Icon::FilePlus, |app, cx| {
            app.new_workspace(cx)
        }),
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
        let target: PathBuf = file;
        commands.push(
            command("Workspace", label, Icon::Layers, move |app, cx| {
                app.open_workspace_file(target.clone(), cx)
            })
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
        command("View", "About dowse", Icon::Info, |app, cx| {
            app.show_dialog(Dialog::About, cx)
        })
        .keywords(&["version"]),
        command("View", "Check for Updates…", Icon::Download, |app, cx| {
            app.check_for_updates(cx)
        })
        .keywords(&["update", "upgrade", "version", "release", "install"]),
        keyed("View", "Developer Tools", Icon::Bug, Cmd::DevTools)
            .keywords(&["logs", "metrics", "debug", "devtools"]),
        command("View", "Toggle Light and Dark Theme", Icon::Moon, |_, _| {
            toggle_appearance()
        })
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

pub fn palette(win: Win) -> impl IntoElement {
    let commands = Rc::new(win.look(commands));
    let query = signal(SharedString::default());
    let (listed, chosen, drawn) = (commands.clone(), commands.clone(), commands);
    let items = move || {
        let query = query.get();
        let flat = !query.trim().is_empty();
        ranked(&listed, &query)
            .into_iter()
            .map(|index| {
                let item = CommandItem::new(index.to_string(), listed[index].label.clone());
                if flat {
                    item
                } else {
                    item.group(listed[index].group)
                }
            })
            .collect::<Vec<_>>()
    };
    command_list()
        .p_2()
        .max_h(px(480.))
        .accessibility_label("Command palette")
        .placeholder("Type a command, a tab, a tag or a qualifier…")
        .filterable(false)
        .auto_focus(true)
        .query(move || Some(query.get()))
        .on_query_change(move |text: &SharedString| query.set(text.clone()))
        .items(items)
        .search_prefix(icon(Icon::Search, 16.).tint_color(theme::muted()))
        .search_bar_style(|s| {
            s.flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .h(px(38.))
                .border_b_1()
                .border_color(theme::border())
        })
        .search_class("flex-1 min-w-0")
        .list_style(|s| s.pt_2())
        .item_class("h-8 px-2 rounded-md focus:bg-accent")
        .group_style(|s| {
            s.px_2()
                .pt_2()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::muted())
        })
        .empty(
            text("No matching command")
                .p_4()
                .text_sm()
                .text_color(theme::muted()),
        )
        .render_item(move |entry: &CommandEntry| {
            let index: Option<usize> = entry.id.parse().ok();
            let flat = entry.group.is_none();
            match index.and_then(|index| drawn.get(index)) {
                Some(command) => item(command, flat).into_element(),
                None => view().into_element(),
            }
        })
        .on_select(move |id: &SharedString| {
            let Some(command) = id.parse().ok().and_then(|index: usize| chosen.get(index)) else {
                return;
            };
            let run = command.run.clone();
            win.act(|app, cx| {
                app.close_dialog(cx);
                run(app, cx);
            });
        })
}

/// One row: icon, label, the group when ranked, a check, and the shortcut.
fn item(command: &PaletteCommand, show_group: bool) -> impl IntoElement + use<> {
    row()
        .flex_1()
        .h_full()
        .gap_2()
        .child(icon(command.icon, 14.).tint_color(theme::muted()))
        .child(line(command.label.clone()).flex_1().text_sm())
        .children(show_group.then(|| note(command.group).flex_none()))
        .children(
            command
                .checked
                .then(|| icon(Icon::Check, 14.).tint_color(theme::foreground())),
        )
        .children(command.shortcut.clone().map(|keys| {
            view()
                .flex_none()
                .px(px(6.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(theme::secondary())
                .child(note(keys))
        }))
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
