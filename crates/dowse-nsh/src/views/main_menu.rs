//! The window's main menu, at the left of the title bar, and the short one
//! at its right.

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use nsh_base::menu_item;
use nsh_core::prelude::*;

use super::Win;
use super::commands::Cmd;
use crate::entity::{Context, act};
use crate::state::app::{Dialog, Page, SearchApp};
use crate::state::hub::IndexJob;
use crate::state::manager::Section;
use crate::state::table::ResultsView;
use crate::state::updates::UpdateHub;
use crate::state::windows::Windows;
use crate::system;
use crate::ui::*;
use dowse::engine::workspace;

pub const REPOSITORY: &str = dowse::app::REPOSITORY;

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

/// The recent workspaces other than the one the window shows.
pub fn recent(win: Win) -> Vec<PathBuf> {
    win.look(|app, cx| {
        Windows::recent(cx)
            .into_iter()
            .filter(|file| Some(file) != app.workspace.as_ref())
            .collect()
    })
}

/// A row that runs `cmd`, showing its shortcut.
fn command(win: Win, label: impl IntoReactive<SharedString>, cmd: Cmd) -> Entry {
    entry(label, move || win.act(|app, cx| cmd.run(app, cx))).shortcut(cmd.shortcut())
}

/// A row that does something without a shortcut.
fn plain(
    win: Win,
    label: &'static str,
    run: impl Fn(&mut SearchApp, &mut Context<SearchApp>) + 'static,
) -> Entry {
    entry(label, move || win.act(|app, cx| run(app, cx)))
}

fn link(label: &'static str, url: String) -> Entry {
    entry(label, move || system::browse(url.clone())).icon(Icon::SquareArrowOutUpRight)
}

fn dark_theme() -> Entry {
    entry("Dark Theme", toggle_appearance).checked(dark)
}

pub fn toggle_appearance() {
    set_color_scheme(if dark() {
        Appearance::Light
    } else {
        Appearance::Dark
    });
}

pub fn main_menu(win: Win) -> impl IntoElement {
    dropdown(
        menu_trigger(Kind::Ghost, Scale::Small, Some(Icon::Menu), None, false).label("Menu"),
        200.,
        vec![
            nested("File", file_menu(win)),
            nested("Workspace", workspace_menu(win)),
            nested("Repositories", repositories_menu(win)),
            nested("View", view_menu(win)),
            nested("Help", help_menu(win)),
        ],
    )
}

/// What is seldom needed from the title bar: the command palette, which
/// its shortcut opens anyway, and the theme.
pub fn more_menu(win: Win) -> impl IntoElement {
    dropdown(
        menu_trigger(
            Kind::Ghost,
            Scale::Small,
            Some(Icon::EllipsisVertical),
            None,
            false,
        )
        .label("More"),
        240.,
        vec![
            command(win, "Command Palette", Cmd::CommandPalette)
                .icon(Icon::Command)
                .into_element(),
            separator(),
            dark_theme().icon(Icon::Moon).into_element(),
        ],
    )
}

fn file_menu(win: Win) -> Vec<AnyElement> {
    vec![
        command(win, "New Window", Cmd::NewWindow).into_element(),
        command(win, "New Tab", Cmd::NewTab).into_element(),
        command(win, "Close Tab", Cmd::CloseTab).into_element(),
        separator(),
        command(win, "Quit", Cmd::Quit).into_element(),
    ]
}

/// The workspace commands, then the recent workspaces, each with a button
/// that takes it off the list.
fn workspace_menu(win: Win) -> Vec<AnyElement> {
    vec![
        heading(move || win.get(SearchApp::workspace_name)),
        plain(win, "New Workspace", |app, cx| app.new_workspace(cx)).into_element(),
        command(win, "Open Workspace…", Cmd::OpenWorkspace).into_element(),
        command(
            win,
            move || {
                if win.get(|app| app.workspace.is_some()) {
                    "Save Workspace As…"
                } else {
                    "Save Workspace…"
                }
            },
            Cmd::SaveWorkspaceAs,
        )
        .into_element(),
        when(
            move || !recent(win).is_empty(),
            || vec![separator(), heading("Recent")],
        )
        .into_element(),
        each(
            move || recent(win),
            |file: &PathBuf| file.clone(),
            move |file, _| recent_row(win, file.get_untracked()),
        ),
    ]
}

fn recent_row(win: Win, file: PathBuf) -> impl IntoElement {
    let (opened, forgotten) = (file.clone(), file.clone());
    menu_item()
        .flex_row()
        .items_center()
        .gap_2()
        .pl_2()
        .pr_1()
        .min_h(px(28.))
        .max_w(px(420.))
        .rounded(theme::RADIUS)
        .hover(|s| s.bg(theme::accent()))
        .focus(|s| s.bg(theme::accent()))
        .on_select(move || {
            let file = opened.clone();
            win.act(|app, cx| app.open_workspace_file(file, cx))
        })
        .child(text(workspace::name(&file)).flex_none().text_sm())
        .child(
            line(short_dir(&file))
                .flex_1()
                .text_xs()
                .text_color(theme::muted()),
        )
        .child(icon_button(
            Icon::Close,
            Scale::Small,
            "Remove from recent workspaces",
            move || act(|cx| Windows::forget_recent(&forgotten, cx)),
        ))
}

fn repositories_menu(win: Win) -> Vec<AnyElement> {
    vec![
        entry("Manage Repositories", move || {
            win.act(|app, cx| app.show_page(Page::Repositories, cx))
        })
        .shortcut(Cmd::ShowRepositories.shortcut())
        .into_element(),
        separator(),
        command(win, "Add Repositories…", Cmd::AddRepository).into_element(),
        plain(win, "Clone from GitHub…", |app, cx| {
            app.open_section(Section::GitHub, cx)
        })
        .into_element(),
        separator(),
        plain(win, "Pull Repositories in Scope", |app, cx| {
            app.pull_scope(cx)
        })
        .into_element(),
        command(win, "Update Indexes in Scope", Cmd::UpdateIndex).into_element(),
        plain(win, "Rebuild Indexes in Scope", |app, cx| {
            app.queue_scope_indexes(IndexJob::Rebuild, cx)
        })
        .into_element(),
        separator(),
        plain(win, "Background Tasks", |app, cx| {
            app.open_section(Section::Tasks, cx)
        })
        .into_element(),
        plain(win, "Repository Settings", |app, cx| {
            app.open_section(Section::Settings, cx)
        })
        .into_element(),
    ]
}

fn view_menu(win: Win) -> Vec<AnyElement> {
    vec![
        command(win, "Back", Cmd::GoBack)
            .disabled(move || !win.get(SearchApp::can_go_back))
            .into_element(),
        command(win, "Forward", Cmd::GoForward)
            .disabled(move || !win.get(SearchApp::can_go_forward))
            .into_element(),
        separator(),
        command(win, "Filters Sidebar", Cmd::ToggleSidebar)
            .checked(move || win.get(|app| app.sidebar_open))
            .into_element(),
        command(win, "Preview Pane", Cmd::TogglePreview)
            .checked(move || win.get(|app| app.tab().preview_open))
            .into_element(),
        command(win, "Results as Table", Cmd::ToggleResultsView)
            .checked(move || win.get(|app| app.tab().view == ResultsView::Table))
            .into_element(),
        separator(),
        command(win, "Command Palette", Cmd::CommandPalette).into_element(),
        dark_theme().into_element(),
        separator(),
        command(win, "Developer Tools", Cmd::DevTools).into_element(),
    ]
}

fn help_menu(win: Win) -> Vec<AnyElement> {
    vec![
        link("dowse on GitHub", REPOSITORY.into()).into_element(),
        link("Release Notes", format!("{REPOSITORY}/releases")).into_element(),
        link("Report an Issue", format!("{REPOSITORY}/issues/new")).into_element(),
        separator(),
        plain(win, "Check for Updates…", |app, cx| {
            app.check_for_updates(cx)
        })
        .into_element(),
        plain(win, "Check for Updates Automatically", |app, cx| {
            let automatic = UpdateHub::automatic(cx);
            if let Err(error) = UpdateHub::set_automatic(!automatic, cx) {
                app.notify_error(error, cx);
            }
        })
        .checked(|| crate::entity::look(UpdateHub::automatic))
        .into_element(),
        separator(),
        plain(win, "About dowse", |app, cx| {
            app.show_dialog(Dialog::About, cx)
        })
        .into_element(),
    ]
}
