//! What a window can be told to do without saying more. One table: the key
//! bindings, and the shortcuts menus, tooltips and the palette show, all
//! come from it.

use nsh_core::prelude::*;

use crate::entity::Context;
use crate::state::app::{Dialog, Page, SearchApp, full_path};
use crate::state::devtools;
use crate::state::hub::IndexJob;
use crate::state::manager::Section;
use crate::state::tasks::TaskHub;
use crate::state::updates::UpdateHub;
use crate::state::windows::Windows;
use crate::system;
use dowse_core::engine::table::ExportFormat;

/// What a window can be told to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PropEnum)]
pub enum Cmd {
    AddRepository,
    /// To the repositories page, or back from it.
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
    ManageRepositories,
    CloneFromGithub,
    ShowTasks,
    ShowSettings,
    PullScope,
    RebuildIndexes,
    ClearScope,
    ClearFilters,
    TogglePathFilter,
    NewWorkspace,
    CheckForUpdates,
    ToggleAutomaticUpdates,
    ShowUpdates,
    About,
    CloseDialog,
    /// Between the light and the dark appearance.
    ToggleTheme,
    // ----- the previewed file
    OpenPreviewed,
    CopyPreviewedPath,
    RevealPreviewed,
    // ----- the repositories page
    PullShown,
    IndexShown,
    /// Select every repository shown, or none once all are.
    ToggleAllShown,
    ClearSelection,
    PullSelected,
    IndexSelected,
    RebuildSelected,
    ApplyBulkTags,
    RemoveSelected,
    ListRemotes,
    StopListing,
    ToggleForks,
    ToggleArchived,
    BrowseDestination,
    CloneSelected,
    BrowseIndexFolder,
    /// Add dowse to Explorer's menu, or take it out.
    ChangeExplorerMenu,
    CancelTasks,
    ClearFinishedTasks,
    // ----- updates
    InstallUpdate,
    CancelUpdate,
    SkipUpdate,
    RestartIntoUpdate,
}

use Cmd::*;

const MAC: bool = cfg!(target_os = "macos");

impl Cmd {
    /// Those with keys.
    pub const KEYED: [Cmd; 26] = [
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
            _ => &[],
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
            ManageRepositories => app.show_page(Page::Repositories, cx),
            CloneFromGithub => app.open_section(Section::GitHub, cx),
            ShowTasks => app.open_section(Section::Tasks, cx),
            ShowSettings => app.open_section(Section::Settings, cx),
            PullScope => app.pull_scope(cx),
            RebuildIndexes => app.queue_scope_indexes(IndexJob::Rebuild, cx),
            ClearScope => app.clear_scope(cx),
            ClearFilters => app.clear_facets(cx),
            TogglePathFilter => app.toggle_path_filter(cx),
            NewWorkspace => app.new_workspace(cx),
            CheckForUpdates => app.check_for_updates(cx),
            ToggleAutomaticUpdates => {
                let automatic = UpdateHub::automatic(cx);
                if let Err(error) = UpdateHub::set_automatic(!automatic, cx) {
                    app.notify_error(error, cx);
                }
            }
            ShowUpdates => app.show_dialog(Dialog::Updates, cx),
            About => app.show_dialog(Dialog::About, cx),
            CloseDialog => app.close_dialog(cx),
            ToggleTheme => system::toggle_appearance(),
            OpenPreviewed => app.open_preview_in_editor(cx),
            CopyPreviewedPath => {
                if let Some((root, path)) = app.previewed() {
                    app.copy_path(&full_path(&root, &path).to_string_lossy(), cx);
                }
            }
            RevealPreviewed => {
                if let Some((root, path)) = app.previewed() {
                    app.reveal(&root, &path);
                }
            }
            PullShown => app.pull_repos(app.shown_ids(cx), cx),
            IndexShown => app.index_repos(&app.shown_ids(cx), IndexJob::Update, cx),
            ToggleAllShown => {
                let shown = app.shown_ids(cx);
                let all = shown.iter().all(|id| app.manager.selected.contains(id));
                app.select_all_shown(!all, cx);
            }
            ClearSelection => app.select_all_shown(false, cx),
            PullSelected => app.pull_repos(app.selected_ids(), cx),
            IndexSelected => app.index_repos(&app.selected_ids(), IndexJob::Update, cx),
            RebuildSelected => app.index_repos(&app.selected_ids(), IndexJob::Rebuild, cx),
            ApplyBulkTags => app.apply_bulk_tags(cx),
            RemoveSelected => app.remove_selected(cx),
            ListRemotes => app.load_github(cx),
            StopListing => app.stop_github(cx),
            ToggleForks => {
                let forks = !app.manager.github.forks;
                app.set_remote_option(Some(forks), None, cx);
            }
            ToggleArchived => {
                let archived = !app.manager.github.archived;
                app.set_remote_option(None, Some(archived), cx);
            }
            BrowseDestination => app.browse_destination(cx),
            CloneSelected => app.clone_selected(cx),
            BrowseIndexFolder => app.browse_external_index_dir(cx),
            ChangeExplorerMenu => app.change_explorer_menu(cx),
            CancelTasks => {
                TaskHub::global(cx).update(cx, |tasks, cx| tasks.cancel_all(cx));
            }
            ClearFinishedTasks => {
                TaskHub::global(cx).update(cx, |tasks, cx| tasks.clear_finished(cx));
            }
            InstallUpdate => UpdateHub::global(cx).update(cx, |hub, cx| hub.install(cx)),
            CancelUpdate => UpdateHub::global(cx).update(cx, |hub, _| hub.cancel_install()),
            SkipUpdate => {
                UpdateHub::global(cx).update(cx, |hub, cx| hub.skip(cx));
                app.close_dialog(cx);
            }
            RestartIntoUpdate => {
                let restarted = UpdateHub::global(cx).update(cx, |hub, cx| hub.restart(cx));
                if let Err(error) = restarted {
                    app.notify_error(error, cx);
                }
            }
        }
    }

    /// Stepping goes on while the key is held.
    pub fn repeats(self) -> bool {
        matches!(
            self,
            NextMatch | PreviousMatch | NextTab | PreviousTab | GoBack | GoForward
        )
    }
}
