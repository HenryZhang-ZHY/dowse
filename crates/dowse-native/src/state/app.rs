//! State and behaviour of a search window: running each tab's query over the
//! repositories in scope, and facet filtering of the results. Tabs live in
//! `tabs.rs`, repository management in `repos.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::state::frames::FrameId;
use crate::state::manager::Manager;
use crate::state::repos::TagInputs;
use crate::state::tabs::{Found, SearchTab};
use crate::state::toasts::Toasts;
use crate::state::windows::Opening;
use crate::state::work::{StopOnDrop, act, background, dispose_after_views};
use crate::state::{frames, windows};
use dowse_core::app::editor::{self, Launch};
use dowse_core::diagnostics::metrics::{Origin, SearchRecord, metrics};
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

/// A search window.
#[derive(Clone, Copy)]
pub struct SearchApp {
    /// Tells this window from the others; see [`Windows`].
    ///
    /// [`Windows`]: crate::state::windows::Windows
    pub id: usize,
    pub owner: Owner,
    pub toasts: Toasts,
    /// The dialog shown over the window.
    pub dialog: Signal<Option<Dialog>>,
    pub page: Signal<Page>,
    /// The saved workspace file, or `None` for an untitled workspace.
    pub workspace: Signal<Option<PathBuf>>,
    /// The user agreed to close the window; don't ask again.
    pub close_confirmed: Stored<bool>,
    /// Ids of the repositories this window uses, each acquired from the hub.
    pub members: Signal<Vec<String>>,
    pub tag_inputs: Signal<TagInputs>,
    /// The repositories page.
    pub manager: Manager,
    pub scope: Signal<Scope>,
    /// Open searches; never empty.
    pub tabs: Signal<Vec<SearchTab>>,
    pub active_tab: Signal<usize>,
    pub next_tab_id: Stored<usize>,
    /// The path filter box is shown, though the search box's `path:` does
    /// the same. It shows anyway while a tab has a path filter.
    pub path_filter_open: Signal<bool>,
    /// The filters sidebar is shown beside the results.
    pub sidebar_open: Signal<bool>,
}

/// The search tabs a window starts with.
#[derive(Clone, Debug, Default)]
pub struct TabsOpening {
    pub queries: Vec<SearchQuery>,
    pub active: usize,
}

impl SearchApp {
    /// A window showing `opening`, with the search tabs of `tabs`.
    pub fn new(id: usize, opening: Opening, tabs: TabsOpening) -> Self {
        let (_, app) = Owner::detached().run(|| {
            nsh_core::element::create_root(|| Self {
                id,
                owner: Owner::current(),
                toasts: Toasts::new(),
                dialog: signal(None),
                page: signal(Page::Search),
                workspace: signal(None),
                close_confirmed: stored(false),
                members: signal(Vec::new()),
                tag_inputs: signal(TagInputs::default()),
                manager: Manager::new(),
                scope: signal(Scope::default()),
                tabs: signal(Vec::new()),
                active_tab: signal(0),
                next_tab_id: stored(1),
                path_filter_open: signal(false),
                sidebar_open: signal(true),
            })
        });
        let mut queries = tabs.queries;
        if queries.is_empty() {
            queries.push(SearchQuery::default());
        }
        app.active_tab.set(tabs.active.min(queries.len() - 1));
        app.tabs.set(
            queries
                .into_iter()
                .map(|query| app.create_tab(query))
                .collect(),
        );
        app.tab().search_input.focus();

        // Load the workspace now, so requests right after opening (such as
        // `--add`) see its repositories.
        let mut errors = windows().take_startup_errors();
        errors.extend(app.apply_workspace(opening).err());
        for error in errors {
            app.notify_error(error);
        }
        app
    }

    /// Bring the window to the front.
    pub fn focus(self) {
        frames().focus(FrameId::Search(self.id));
    }

    /// Let go of what the window uses, as it closes.
    pub fn closed(self) {
        self.tabs.get().into_iter().for_each(SearchTab::close);
        self.manager.github.loading.stop();
        self.release_repositories();
        dispose_after_views(self.owner);
    }

    /// Do `task` for as long as the window is open.
    pub fn spawn(self, task: impl Future<Output = ()> + 'static) {
        self.owner.run(|| spawn(task));
    }

    /// The window has the focus.
    pub fn activated(self) {
        windows().activated(self.id);
        self.prefer_scope();
    }

    // ----- telling the user -------------------------------------------------

    pub fn notify_info(self, text: impl Into<String>) {
        self.toasts.push(text.into(), false);
    }

    pub fn notify_error(self, text: impl Into<String>) {
        self.toasts.push(text.into(), true);
    }

    pub fn show_dialog(self, dialog: Dialog) {
        self.dialog.set(Some(dialog));
    }

    pub fn close_dialog(self) {
        self.dialog.set(None);
    }

    /// Forget every tab's results, as when the workspace changes.
    pub fn reset_search(self) {
        for tab in self.tabs.get() {
            tab.search.stop();
            tab.searching.set(false);
            tab.facet_filter.set(FacetFilter::default());
            tab.set_found(None);
            tab.preview.close();
            tab.stale.replace(true);
        }
        self.forget_history();
    }

    /// The search box or path filter of the current tab was typed in.
    pub fn query_typed(self) {
        self.run_search(true);
    }

    /// Search for what is typed without waiting for more.
    pub fn query_submitted(self) {
        self.run_search(false);
        self.settle_search();
    }

    /// Go to `page`, a step of the current tab's history as following a link
    /// is.
    pub fn show_page(self, page: Page) {
        self.note_page(page);
        self.set_page(page);
    }

    /// Show `page`, as Back and Forward do, without making it a step.
    pub fn set_page(self, page: Page) {
        if page == Page::Repositories && self.page.get() != page {
            self.manager.forget_disk_state();
        }
        self.page.set(page);
        if page == Page::Search {
            self.tab().search_input.focus();
        }
    }

    /// Show the search page with the current tab's search box focused.
    pub fn show_search(self) {
        self.show_page(Page::Search);
    }

    // ----- searching --------------------------------------------------------

    /// What is searched changed (repositories, their indexes or the scope):
    /// search again in the current tab, and in the others once shown.
    pub fn schedule_search(self, debounce: bool) {
        let active = self.tab();
        for tab in self.tabs.get().into_iter().filter(|tab| *tab != active) {
            tab.search.stop();
            tab.stale.replace(true);
        }
        self.run_search(debounce);
    }

    /// Search the repositories in scope for the current tab's query,
    /// replacing any search in flight.
    pub fn run_search(self, debounce: bool) {
        let tab = self.tab();
        let query = tab.query();
        self.note_search(&query);
        tab.search.stop();
        tab.stale.replace(false);

        if query.is_empty() {
            tab.query_error.set(None);
            tab.searching.set(false);
            tab.set_found(None);
            tab.preview.close();
            windows().save();
            return;
        }
        let compiled = match CompiledQuery::new(&query) {
            Ok(compiled) => compiled,
            Err(error) => {
                tab.query_error.set(Some(error));
                tab.searching.set(false);
                return;
            }
        };
        tab.query_error.set(None);
        // Repositories still loading trigger another search when they finish.
        tab.searching.set(true);
        let (sources, waiting) = self.search_sources();
        if sources.is_empty() && waiting {
            return;
        }

        let stop = StopOnDrop::default();
        let matcher = compiled.matcher.clone();
        tab.search.start(async move {
            if debounce {
                timer(SEARCH_DEBOUNCE).await;
            }
            let cancel = stop.flag();
            let outcome = background(move || {
                search::search(&sources, &compiled, &SearchLimits::default(), &cancel)
            })
            .await;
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
            act(|| {
                tab.searching.set(waiting);
                tab.set_found(Some(Found {
                    outcome: Arc::new(outcome),
                    matcher,
                }));
                let place = tab
                    .scroll_on_results
                    .with(|place| place.take_if(|(scrolled, _)| *scrolled == query));
                if let Some((_, offset)) = place {
                    tab.scroll.scroll_to(offset);
                }
                // Mark the new query's matches in the file being previewed.
                tab.load_preview();
                // Each tab's query is part of the session.
                windows().save();
            });
        });
    }

    pub fn toggle_facet(self, kind: FacetKind, value: String) {
        self.note_view();
        self.tab().filter(|filter| filter.toggle(kind, value));
        self.settle_search();
    }

    pub fn clear_facet(self, kind: &FacetKind) {
        let tab = self.tab();
        if tab.facet_filter.with(|filter| filter.get(kind).is_none()) {
            return;
        }
        self.note_view();
        tab.filter(|filter| filter.clear(kind));
        self.settle_search();
    }

    pub fn clear_facets(self) {
        self.tab().filter(|filter| *filter = FacetFilter::default());
    }

    pub fn toggle_expanded(self, key: String) {
        self.tab().expanded.update(|expanded| {
            if !expanded.remove(&key) {
                expanded.insert(key);
            }
        });
    }

    pub fn toggle_case_sensitive(self) {
        self.toggle_option(self.tab().case_sensitive);
    }

    pub fn toggle_whole_word(self) {
        self.toggle_option(self.tab().whole_word);
    }

    pub fn toggle_regex(self) {
        self.toggle_option(self.tab().regex);
    }

    fn toggle_option(self, option: Signal<bool>) {
        option.update(|on| *on = !*on);
        self.run_search(false);
        self.settle_search();
    }

    // ----- opening hits -----------------------------------------------------

    pub fn open_hit(self, root: &Path, path: &str, line: usize) {
        let file = full_path(root, path);
        match editor::resolve(&file, line) {
            Launch::Command { program, args } => {
                if let Err(error) = editor::spawn(&program, &args) {
                    self.notify_error(format!(
                        "Could not start {}: {error}. Set {} to choose an editor.",
                        program.display(),
                        editor::EDITOR_ENV
                    ));
                }
            }
            Launch::System => crate::system::open(file),
        }
    }

    pub fn reveal(self, root: &Path, path: &str) {
        crate::system::reveal(full_path(root, path));
    }

    pub fn copy_path(self, path: &str) {
        crate::system::copy(path.to_string());
        self.notify_info(format!("Copied {path}"));
    }

    // ----- commands ----------------------------------------------------------

    /// Go to the repositories, or back to the search from there.
    pub fn toggle_repositories(self) {
        let page = if self.page.get() == Page::Repositories {
            Page::Search
        } else {
            Page::Repositories
        };
        self.show_page(page);
    }

    pub fn focus_path_filter(self) {
        self.show_search();
        self.path_filter_open.set(true);
        self.tab().path_input.focus();
    }

    pub fn toggle_sidebar(self) {
        self.sidebar_open.update(|open| *open = !*open);
    }

    /// Whether the path filter box is shown.
    pub fn path_filter_shown(self) -> bool {
        self.path_filter_open.get() || !self.tab().path_input.is_blank()
    }

    /// Show the path filter box and focus it, or hide it and drop the
    /// current tab's path filter.
    pub fn toggle_path_filter(self) {
        if self.path_filter_shown() {
            self.path_filter_open.set(false);
            let input = self.tab().path_input;
            if !input.value().is_empty() {
                input.set("");
                self.run_search(false);
            }
            self.tab().search_input.focus();
        } else {
            self.focus_path_filter();
        }
    }

    pub fn close_current_tab(self) {
        self.close_tab(self.active_tab.get());
    }
}

pub fn full_path(root: &Path, path: &str) -> PathBuf {
    root.join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
}
