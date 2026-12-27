//! State and behaviour of the main view: running each tab's query over the
//! repositories in scope, and facet filtering of the results. Tabs live in
//! `tabs.rs`, repository management in `repos.rs`; rendering in `render.rs`
//! and `repos_page.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use dowse_core::diagnostics::metrics::{Origin, SearchRecord, metrics};

use nsh_core::prelude::PropEnum;

use crate::entity::*;

use crate::state::hub::{HubEvent, RepoHub};
use crate::state::manager::Manager;
use crate::state::repos::TagInputs;
use crate::state::tabs::SearchTab;
use crate::state::toasts::Toasts;
use crate::state::windows::{Opening, Windows};
use dowse_core::app::editor::{self, Launch};
use dowse_core::engine::facets::{FacetFilter, FacetKind};
use dowse_core::engine::query::{CompiledQuery, SearchQuery};
use dowse_core::engine::repo::Scope;
use dowse_core::engine::search::{self, SearchLimits};

/// Pause after a keystroke before searching, so typing a word runs one search.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(120);

/// A dialog over a search window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PropEnum)]
pub enum Dialog {
    About,
    Updates,
    CommandPalette,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Search,
    Repositories,
}

pub struct SearchApp {
    /// Tells this window from the others; see [`Windows`].
    pub id: usize,
    pub toasts: Entity<Toasts>,
    /// The dialog shown over the window.
    pub dialog: Option<Dialog>,
    pub page: Page,
    pub hub: Entity<RepoHub>,
    /// The saved workspace file, or `None` for an untitled workspace.
    pub workspace: Option<PathBuf>,
    /// The user agreed to close the window; don't ask again.
    pub close_confirmed: bool,
    /// Ids of the repositories this window uses, each acquired from the hub.
    pub members: Vec<String>,
    pub tag_inputs: TagInputs,
    /// The repositories page.
    pub manager: Manager,
    pub scope: Scope,
    /// Open searches; never empty.
    pub tabs: Vec<SearchTab>,
    pub active_tab: usize,
    pub next_tab_id: usize,
    /// The path filter box is shown, though the search box's `path:` does
    /// the same. It shows anyway while a tab has a path filter.
    pub path_filter_open: bool,
    /// The filters sidebar is shown beside the results.
    pub sidebar_open: bool,
    _subscriptions: Vec<Subscription>,
}

/// The search tabs a window starts with.
#[derive(Clone, Debug, Default)]
pub struct TabsOpening {
    pub queries: Vec<SearchQuery>,
    pub active: usize,
}

impl SearchApp {
    /// A window showing `opening`, with the search tabs of `tabs`.
    pub fn new(id: usize, opening: Opening, tabs: TabsOpening, cx: &mut Context<Self>) -> Self {
        let hub = RepoHub::global(cx);
        let subscriptions = vec![cx.subscribe(&hub, |this, event: &HubEvent, cx| {
            this.on_hub_event(event, cx)
        })];
        let toasts = cx.new(|_| Toasts::default());
        let mut this = Self {
            id,
            toasts,
            dialog: None,
            page: Page::Search,
            hub,
            workspace: None,
            close_confirmed: false,
            members: Vec::new(),
            tag_inputs: TagInputs::default(),
            manager: Manager::new(cx),
            scope: Scope::default(),
            tabs: Vec::new(),
            active_tab: 0,
            next_tab_id: 0,
            path_filter_open: false,
            sidebar_open: true,
            _subscriptions: subscriptions,
        };
        let mut queries = tabs.queries;
        if queries.is_empty() {
            queries.push(SearchQuery::default());
        }
        for query in queries {
            let tab = this.create_tab(query);
            this.tabs.push(tab);
        }
        this.active_tab = tabs.active.min(this.tabs.len() - 1);
        this.tab().search_input.focus();

        // Load the workspace now, so requests right after opening (such as
        // `--add`) see its repositories.
        let mut errors = Windows::take_startup_errors(cx);
        errors.extend(this.apply_workspace(opening, cx).err());
        for error in errors {
            this.notify_error(error, cx);
        }
        this
    }

    /// Let go of what the window uses, as it closes.
    pub fn closed(&mut self, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            tab.cancel();
        }
        self.manager.github.stop_listing();
        self.release_repositories(cx);
    }

    /// The window has the focus.
    pub fn activated(&mut self, cx: &mut Context<Self>) {
        Windows::activated(self.id, cx);
        self.prefer_scope(cx);
    }

    // ----- telling the user -------------------------------------------------

    pub fn notify_info(&self, text: impl Into<String>, cx: &mut App) {
        self.toasts
            .update(cx, |toasts, cx| toasts.push(text.into(), false, cx));
    }

    pub fn notify_error(&self, text: impl Into<String>, cx: &mut App) {
        self.toasts
            .update(cx, |toasts, cx| toasts.push(text.into(), true, cx));
    }

    pub fn show_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        self.dialog = Some(dialog);
        cx.notify();
    }

    pub fn close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        cx.notify();
    }

    /// Forget every tab's results, as when the workspace changes.
    pub fn reset_search(&mut self, cx: &mut Context<Self>) {
        for tab in &mut self.tabs {
            tab.cancel();
            tab.searching = false;
            tab.facet_filter = FacetFilter::default();
            tab.set_results(None);
            tab.preview = None;
            tab.stale = true;
        }
        self.forget_history();
        cx.notify();
    }

    /// The search box or path filter of the current tab was typed in.
    pub fn query_typed(&mut self, cx: &mut Context<Self>) {
        self.run_search(true, cx);
    }

    /// Search for what is typed without waiting for more.
    pub fn query_submitted(&mut self, cx: &mut Context<Self>) {
        self.run_search(false, cx);
        self.settle_search();
    }

    /// Go to `page`, a step of the current tab's history as following a link
    /// is.
    pub fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.note_page(page);
        self.set_page(page, cx);
    }

    /// Show `page`, as Back and Forward do, without making it a step.
    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == Page::Repositories && self.page != page {
            self.manager.forget_disk_state();
        }
        self.page = page;
        if page == Page::Search {
            self.tab().search_input.focus();
        }
        cx.notify();
    }

    /// Show the search page with the current tab's search box focused.
    pub fn show_search(&mut self, cx: &mut Context<Self>) {
        self.show_page(Page::Search, cx);
    }

    // ----- searching --------------------------------------------------------

    /// What is searched changed (repositories, their indexes or the scope):
    /// search again in the current tab, and in the others once shown.
    pub fn schedule_search(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let active = self.active_tab;
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if index != active {
                tab.cancel();
                tab.stale = true;
            }
        }
        self.run_search(debounce, cx);
    }

    /// Search the repositories in scope for the current tab's query,
    /// replacing any search in flight.
    pub fn run_search(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let (sources, waiting) = self.search_sources(cx);
        let query = self.tab().query();
        self.note_search(&query, cx);
        let tab = self.tab_mut();
        tab.cancel();
        tab.stale = false;

        if query.is_empty() {
            tab.query_error = None;
            tab.searching = false;
            tab.set_results(None);
            tab.preview = None;
            Windows::save(cx);
            cx.notify();
            return;
        }
        let compiled = match CompiledQuery::new(&query) {
            Ok(compiled) => compiled,
            Err(error) => {
                tab.query_error = Some(error);
                tab.searching = false;
                cx.notify();
                return;
            }
        };
        tab.query_error = None;
        // Repositories still loading trigger another search when they finish.
        tab.searching = true;
        if sources.is_empty() && waiting {
            cx.notify();
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        tab.search_cancel = cancel.clone();
        let tab_id = tab.id;
        let matcher = compiled.matcher.clone();
        tab.search_task = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.timer(SEARCH_DEBOUNCE).await;
            }
            let outcome = cx
                .background_spawn(move || {
                    search::search(&sources, &compiled, &SearchLimits::default(), &cancel)
                })
                .await;
            if outcome.cancelled {
                return;
            }
            metrics().record_search(SearchRecord::new(Origin::Window, &query.pattern, &outcome));
            log::debug!(
                "searched {:?}: {} lines in {} files, read {} of {} files in {} repositories, {:.1?}",
                query.pattern,
                outcome.matched_lines,
                outcome.files.len(),
                outcome.searched_files,
                outcome.corpus_files,
                outcome.repos,
                outcome.elapsed
            );
            this.update(cx, |this, cx| {
                if let Some(index) = this.tabs.iter().position(|tab| tab.id == tab_id) {
                    let tab = &mut this.tabs[index];
                    tab.searching = waiting;
                    tab.set_results(Some((outcome, matcher)));
                    if let Some((_, offset)) = tab
                        .scroll_on_results
                        .take_if(|(scrolled, _)| *scrolled == query)
                    {
                        tab.scroll.scroll_to(offset);
                    }
                    // Mark the new query's matches in the file being previewed.
                    if tab.preview.is_some() {
                        this.load_preview(index, false, cx);
                    }
                }
                this.show_table_if_wanted(cx);
                // Each tab's query is part of the session.
                Windows::save(cx);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn toggle_facet(&mut self, kind: FacetKind, value: String, cx: &mut Context<Self>) {
        self.note_view();
        let tab = self.tab_mut();
        tab.facet_filter.toggle(kind, value);
        tab.refresh_visible();
        self.show_table_if_wanted(cx);
        self.settle_search();
        cx.notify();
    }

    pub fn clear_facet(&mut self, kind: &FacetKind, cx: &mut Context<Self>) {
        if self.tab().facet_filter.get(kind).is_none() {
            return;
        }
        self.note_view();
        let tab = self.tab_mut();
        tab.facet_filter.clear(kind);
        tab.refresh_visible();
        self.show_table_if_wanted(cx);
        self.settle_search();
        cx.notify();
    }

    pub fn clear_facets(&mut self, cx: &mut Context<Self>) {
        let tab = self.tab_mut();
        tab.facet_filter = FacetFilter::default();
        tab.refresh_visible();
        self.show_table_if_wanted(cx);
        cx.notify();
    }

    pub fn toggle_expanded(&mut self, key: String, cx: &mut Context<Self>) {
        let tab = self.tab_mut();
        if !tab.expanded.remove(&key) {
            tab.expanded.insert(key);
        }
        cx.notify();
    }

    pub fn set_case_sensitive(&mut self, value: bool, cx: &mut Context<Self>) {
        self.tab_mut().case_sensitive = value;
        self.run_search(false, cx);
        self.settle_search();
    }

    pub fn set_whole_word(&mut self, value: bool, cx: &mut Context<Self>) {
        self.tab_mut().whole_word = value;
        self.run_search(false, cx);
        self.settle_search();
    }

    pub fn set_regex(&mut self, value: bool, cx: &mut Context<Self>) {
        self.tab_mut().regex = value;
        self.run_search(false, cx);
        self.settle_search();
    }

    // ----- opening hits -----------------------------------------------------

    pub fn open_hit(&mut self, root: &Path, path: &str, line: usize, cx: &mut Context<Self>) {
        let file = full_path(root, path);
        match editor::resolve(&file, line) {
            Launch::Command { program, args } => {
                if let Err(error) = editor::spawn(&program, &args) {
                    self.notify_error(
                        format!(
                            "Could not start {}: {error}. Set {} to choose an editor.",
                            program.display(),
                            editor::EDITOR_ENV
                        ),
                        cx,
                    );
                }
            }
            Launch::System => crate::system::open(file),
        }
    }

    pub fn reveal(&self, root: &Path, path: &str) {
        crate::system::reveal(full_path(root, path));
    }

    pub fn copy_path(&mut self, path: &str, cx: &mut Context<Self>) {
        crate::system::copy(path.to_string());
        self.notify_info(format!("Copied {path}"), cx);
    }

    // ----- commands ----------------------------------------------------------

    /// Go to the repositories, or back to the search from there.
    pub fn toggle_repositories(&mut self, cx: &mut Context<Self>) {
        let page = if self.page == Page::Repositories {
            Page::Search
        } else {
            Page::Repositories
        };
        self.show_page(page, cx);
    }

    pub fn focus_path_filter(&mut self, cx: &mut Context<Self>) {
        self.show_search(cx);
        self.path_filter_open = true;
        self.tab().path_input.focus();
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    /// Whether the path filter box is shown.
    pub fn path_filter_shown(&self) -> bool {
        self.path_filter_open || !self.tab().path_input.is_blank()
    }

    /// Show the path filter box and focus it, or hide it and drop the
    /// current tab's path filter.
    pub fn toggle_path_filter(&mut self, cx: &mut Context<Self>) {
        if self.path_filter_shown() {
            self.path_filter_open = false;
            let input = self.tab().path_input.clone();
            if !input.value().is_empty() {
                input.set("");
                self.run_search(false, cx);
            }
            self.tab().search_input.focus();
            cx.notify();
        } else {
            self.focus_path_filter(cx);
        }
    }

    pub fn toggle_case_sensitive(&mut self, cx: &mut Context<Self>) {
        self.set_case_sensitive(!self.tab().case_sensitive, cx);
    }

    pub fn toggle_whole_word(&mut self, cx: &mut Context<Self>) {
        self.set_whole_word(!self.tab().whole_word, cx);
    }

    pub fn toggle_regex(&mut self, cx: &mut Context<Self>) {
        self.set_regex(!self.tab().regex, cx);
    }

    pub fn close_current_tab(&mut self, cx: &mut Context<Self>) {
        self.close_tab(self.active_tab, cx);
    }
}

pub fn full_path(root: &Path, path: &str) -> PathBuf {
    root.join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
}
