//! What a window can be told to do from the keyboard. One table: the key
//! bindings, and the shortcuts menus, tooltips and the palette show, all
//! come from it.

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use super::Win;
use crate::entity::Context;
use crate::state::app::{Dialog, SearchApp};
use crate::state::devtools;
use crate::state::hub::IndexJob;
use crate::state::windows::Windows;
use crate::system;
use dowse::engine::table::ExportFormat;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    AddRepository,
    ShowRepositories,
    FocusSearch,
    CommandPalette,
    FocusPathFilter,
    UpdateIndex,
    NewWindow,
    OpenWorkspace,
    SaveWorkspaceAs,
    NewTab,
    CloseTab,
    NextTab,
    PreviousTab,
    ClosePreview,
    TogglePreview,
    ToggleSidebar,
    NextMatch,
    PreviousMatch,
    ExportResults,
    DevTools,
    ToggleCaseSensitive,
    ToggleWholeWord,
    ToggleRegex,
    ToggleResultsView,
    GoBack,
    GoForward,
    Quit,
}

use Cmd::*;

const MAC: bool = cfg!(target_os = "macos");

impl Cmd {
    pub const ALL: [Cmd; 27] = [
        AddRepository,
        ShowRepositories,
        FocusSearch,
        CommandPalette,
        FocusPathFilter,
        UpdateIndex,
        NewWindow,
        OpenWorkspace,
        SaveWorkspaceAs,
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        ClosePreview,
        TogglePreview,
        ToggleSidebar,
        NextMatch,
        PreviousMatch,
        ExportResults,
        DevTools,
        ToggleCaseSensitive,
        ToggleWholeWord,
        ToggleRegex,
        ToggleResultsView,
        GoBack,
        GoForward,
        Quit,
    ];

    /// The keystrokes that run it, the one to show first.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            AddRepository => &["mod+o"],
            ShowRepositories => &["mod+,"],
            FocusSearch => &["mod+f"],
            CommandPalette => &["mod+k", "mod+shift+p"],
            FocusPathFilter => &["mod+p"],
            UpdateIndex => &["mod+shift+r"],
            NewWindow => &["mod+shift+n"],
            OpenWorkspace => &["mod+shift+o"],
            SaveWorkspaceAs => &["mod+shift+s"],
            NewTab => &["mod+t"],
            CloseTab => &["mod+w"],
            NextTab => &["ctrl+tab", "ctrl+pagedown"],
            PreviousTab => &["ctrl+shift+tab", "ctrl+pageup"],
            ClosePreview => &["escape"],
            // VS Code's secondary side bar.
            TogglePreview => &["mod+alt+b"],
            ToggleSidebar => &["mod+b"],
            NextMatch => &["f4"],
            PreviousMatch => &["shift+f4"],
            ExportResults => &["mod+shift+e"],
            DevTools => &["mod+shift+i", "f12"],
            // VS Code's search toggles. On macOS plain Option and a letter
            // types a character.
            ToggleCaseSensitive if MAC => &["cmd+alt+c"],
            ToggleCaseSensitive => &["alt+c"],
            ToggleWholeWord if MAC => &["cmd+alt+w"],
            ToggleWholeWord => &["alt+w"],
            ToggleRegex if MAC => &["cmd+alt+r"],
            ToggleRegex => &["alt+r"],
            ToggleResultsView if MAC => &["cmd+alt+t"],
            ToggleResultsView => &["alt+t"],
            // VS Code's; Option and Left moves by word in the search box.
            GoBack if MAC => &["ctrl+-"],
            GoBack => &["alt+left"],
            GoForward if MAC => &["ctrl+shift+-"],
            GoForward => &["alt+right"],
            // macOS's own menu quits the app.
            Quit => &[],
        }
    }

    /// How its shortcut reads on this machine: `Ctrl+K`, `⌘K`.
    pub fn shortcut(self) -> Option<String> {
        self.keys().first().map(|keys| key_label(keys).to_string())
    }

    /// `what`, followed by the shortcut.
    pub fn tip(self, what: &str) -> String {
        match self.shortcut() {
            Some(shortcut) => format!("{what} ({shortcut})"),
            None => what.to_string(),
        }
    }

    pub fn run(self, app: &mut SearchApp, cx: &mut Context<SearchApp>) {
        match self {
            AddRepository => app.prompt_for_repositories(cx),
            ShowRepositories => app.toggle_repositories(cx),
            FocusSearch => app.show_search(cx),
            CommandPalette => app.show_dialog(Dialog::CommandPalette, cx),
            FocusPathFilter => app.focus_path_filter(cx),
            UpdateIndex => app.queue_scope_indexes(IndexJob::Update, cx),
            // Opening a window reads every open one, this one too.
            NewWindow => cx.defer(Windows::new_window),
            OpenWorkspace => app.prompt_open_workspace(cx),
            SaveWorkspaceAs => app.save_workspace_as(cx).detach(),
            NewTab => app.open_tab(cx),
            CloseTab => app.close_current_tab(cx),
            NextTab => app.cycle_tab(true, cx),
            PreviousTab => app.cycle_tab(false, cx),
            ClosePreview => {
                if app.tab().preview_open {
                    app.close_preview(cx);
                }
            }
            TogglePreview => app.toggle_preview(cx),
            ToggleSidebar => app.toggle_sidebar(cx),
            NextMatch => app.step_match(true, cx),
            PreviousMatch => app.step_match(false, cx),
            ExportResults => app.export_results(ExportFormat::Csv, cx),
            DevTools => cx.defer(devtools::open),
            ToggleCaseSensitive => app.toggle_case_sensitive(cx),
            ToggleWholeWord => app.toggle_whole_word(cx),
            ToggleRegex => app.toggle_regex(cx),
            ToggleResultsView => app.toggle_view(cx),
            GoBack => app.go_back(cx),
            GoForward => app.go_forward(cx),
            Quit => system::quit(),
        }
    }

    /// Stepping goes on while the key is held.
    fn repeats(self) -> bool {
        matches!(
            self,
            NextMatch | PreviousMatch | NextTab | PreviousTab | GoBack | GoForward
        )
    }
}

/// Bind every command's keys in the window being made. A dialog keeps them
/// to itself while it is open.
pub fn bind_keys(win: Win) {
    for cmd in Cmd::ALL {
        for keys in cmd.keys() {
            let options = KeyOptions {
                when: When::Always,
                repeat: cmd.repeats(),
                ..Default::default()
            };
            on_key_with(keys, options, move |_| {
                win.act(|app, cx| {
                    if app.dialog.is_none() {
                        cmd.run(app, cx);
                    }
                })
            });
        }
    }
}
