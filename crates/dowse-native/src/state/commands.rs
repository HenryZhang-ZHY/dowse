//! What a window can be told to do without saying more. One table: the key
//! bindings, and the shortcuts menus, tooltips and the palette show, all
//! come from it.

use nsh_core::prelude::*;

use crate::state::app::{Dialog, Page, SearchApp, full_path};
use crate::state::hub::IndexJob;
use crate::state::manager::Section;
use crate::state::windows::Opening;
use crate::state::{devtools, tasks, updates, windows};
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

    pub fn run(self, app: SearchApp) {
        match self {
            AddRepository => app.prompt_for_repositories(),
            ShowRepositories => app.toggle_repositories(),
            FocusSearch => app.show_search(),
            CommandPalette => app.show_dialog(Dialog::CommandPalette),
            FocusPathFilter => app.focus_path_filter(),
            UpdateIndex => app.queue_scope_indexes(IndexJob::Update),
            NewWindow => {
                windows().open_window(Opening::empty());
            }
            OpenWorkspace => app.prompt_open_workspace(),
            SaveWorkspaceAs => app.spawn(async move {
                app.save_workspace_as().await;
            }),
            NewTab => app.open_tab(),
            CloseTab => app.close_current_tab(),
            NextTab => app.cycle_tab(true),
            PreviousTab => app.cycle_tab(false),
            ClosePreview => {
                if app.tab().preview_open.get() {
                    app.close_preview();
                }
            }
            TogglePreview => app.toggle_preview(),
            ToggleSidebar => app.toggle_sidebar(),
            NextMatch => app.step_match(true),
            PreviousMatch => app.step_match(false),
            ExportResults => app.export_results(ExportFormat::Csv),
            DevTools => devtools().open(),
            ToggleCaseSensitive => app.toggle_case_sensitive(),
            ToggleWholeWord => app.toggle_whole_word(),
            ToggleRegex => app.toggle_regex(),
            ToggleResultsView => app.toggle_view(),
            GoBack => app.go_back(),
            GoForward => app.go_forward(),
            Quit => system::quit(),
            ManageRepositories => app.show_page(Page::Repositories),
            CloneFromGithub => app.open_section(Section::GitHub),
            ShowTasks => app.open_section(Section::Tasks),
            ShowSettings => app.open_section(Section::Settings),
            PullScope => app.pull_scope(),
            RebuildIndexes => app.queue_scope_indexes(IndexJob::Rebuild),
            ClearScope => app.clear_scope(),
            ClearFilters => app.clear_facets(),
            TogglePathFilter => app.toggle_path_filter(),
            NewWorkspace => app.new_workspace(),
            CheckForUpdates => app.check_for_updates(),
            ToggleAutomaticUpdates => {
                let automatic = updates().automatic();
                if let Err(error) = updates().set_automatic(!automatic) {
                    app.notify_error(error);
                }
            }
            ShowUpdates => app.show_dialog(Dialog::Updates),
            About => app.show_dialog(Dialog::About),
            CloseDialog => app.close_dialog(),
            ToggleTheme => system::toggle_appearance(),
            OpenPreviewed => app.open_preview_in_editor(),
            CopyPreviewedPath => {
                if let Some((root, path)) = app.previewed() {
                    app.copy_path(&full_path(&root, &path).to_string_lossy());
                }
            }
            RevealPreviewed => {
                if let Some((root, path)) = app.previewed() {
                    app.reveal(&root, &path);
                }
            }
            PullShown => app.pull_repos(app.shown_ids()),
            IndexShown => app.index_repos(&app.shown_ids(), IndexJob::Update),
            ToggleAllShown => {
                let shown = app.shown_ids();
                let all = app
                    .manager
                    .selected
                    .with(|selected| shown.iter().all(|id| selected.contains(id)));
                app.select_all_shown(!all);
            }
            ClearSelection => app.select_all_shown(false),
            PullSelected => app.pull_repos(app.selected_ids()),
            IndexSelected => app.index_repos(&app.selected_ids(), IndexJob::Update),
            RebuildSelected => app.index_repos(&app.selected_ids(), IndexJob::Rebuild),
            ApplyBulkTags => app.apply_bulk_tags(),
            RemoveSelected => app.remove_selected(),
            ListRemotes => app.load_github(),
            StopListing => app.stop_github(),
            ToggleForks => {
                app.manager.github.forks.update(|forks| *forks = !*forks);
            }
            ToggleArchived => {
                let archived = app.manager.github.archived;
                archived.update(|archived| *archived = !*archived);
            }
            BrowseDestination => app.browse_destination(),
            CloneSelected => app.clone_selected(),
            BrowseIndexFolder => app.browse_external_index_dir(),
            ChangeExplorerMenu => app.change_explorer_menu(),
            CancelTasks => {
                tasks().cancel_all();
            }
            ClearFinishedTasks => tasks().clear_finished(),
            InstallUpdate => updates().install(),
            CancelUpdate => updates().cancel_install(),
            SkipUpdate => {
                updates().skip();
                app.close_dialog();
            }
            RestartIntoUpdate => {
                if let Err(error) = updates().restart() {
                    app.notify_error(error);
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
