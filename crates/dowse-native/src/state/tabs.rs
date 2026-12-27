//! Search tabs: each holds a query, its options and results, so several
//! searches can stay open in a window and be switched between. The
//! repositories and scope belong to the window and are shared by every tab.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::entity::*;
use regex::Regex;

use crate::state::app::{Page, SearchApp};
use crate::state::field::TextField;
use crate::state::history::History;
use crate::state::preview::Preview;
use crate::state::scroll::{ListOffset, ListScroll};
use crate::state::table::{ResultsTable, ResultsView};
use crate::state::windows::Windows;
use dowse_core::engine::facets::{FacetFilter, Facets};
use dowse_core::engine::query::SearchQuery;
use dowse_core::engine::search::{FileMatch, SearchOutcome};

/// Characters of the query shown on a tab.
const TAB_LABEL_CHARS: usize = 24;

pub struct SearchTab {
    /// Stays the same while tabs open and close around it.
    pub id: usize,
    pub search_input: TextField,
    pub path_input: TextField,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub results: Option<Results>,
    pub query_error: Option<String>,
    /// A search is running (or waiting for repositories to load).
    pub searching: bool,
    pub facet_filter: FacetFilter,
    /// Files whose every kept line is shown, keyed by [`file_key`].
    pub expanded: HashSet<String>,
    pub scroll: ListScroll,
    pub search_task: Option<Task<()>>,
    pub search_cancel: Arc<AtomicBool>,
    /// What is searched changed while the tab was in the background, so it
    /// searches again when shown.
    pub stale: bool,
    /// The result file shown beside the results.
    pub preview: Option<Preview>,
    /// The preview pane is shown. Previewing a line opens it; the title bar
    /// hides and shows it again, keeping its file, or opens it empty.
    pub preview_open: bool,
    /// The searches to go back and forward to.
    pub history: History,
    /// Where to scroll the results once this query's search finishes, as
    /// going back to it does.
    pub scroll_on_results: Option<(SearchQuery, ListOffset)>,
    pub view: ResultsView,
    /// The results as a table, built when first shown and dropped when the
    /// results or facet filters change.
    pub table: Option<Entity<ResultsTable>>,
}

/// A finished search and the facet view over it.
pub struct Results {
    pub outcome: Arc<SearchOutcome>,
    /// The line matcher that found them, which the preview marks matches with.
    pub matcher: Regex,
    pub facets: Facets,
    /// Indexes into `outcome.files` that pass the facet filters.
    pub visible: Vec<usize>,
}

impl Results {
    pub fn file(&self, visible_index: usize) -> Option<&FileMatch> {
        let index = *self.visible.get(visible_index)?;
        self.outcome.files.get(index)
    }
}

/// Identifies a result file across repositories.
pub fn file_key(file: &FileMatch) -> String {
    format!("{}\u{0}{}", file.repo.id, file.path)
}

impl SearchTab {
    pub fn query(&self) -> SearchQuery {
        SearchQuery {
            pattern: self.search_input.value(),
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            regex: self.regex,
            path_filter: self.path_input.value().trim().to_string(),
        }
    }

    /// What the tab strip shows: the query, shortened.
    pub fn label(&self) -> String {
        let pattern = self.search_input.value();
        let pattern = pattern.trim();
        if pattern.is_empty() {
            return "New search".into();
        }
        let mut label: String = pattern.chars().take(TAB_LABEL_CHARS).collect();
        if pattern.chars().count() > TAB_LABEL_CHARS {
            label.push('…');
        }
        label
    }

    /// Stop the search in flight, if any.
    pub fn cancel(&mut self) {
        self.search_cancel.store(true, Ordering::Relaxed);
        self.search_task = None;
    }

    pub fn set_results(&mut self, outcome: Option<(SearchOutcome, Regex)>) {
        self.expanded.clear();
        self.results = outcome.map(|(outcome, matcher)| Results {
            outcome: Arc::new(outcome),
            matcher,
            facets: Facets::default(),
            visible: Vec::new(),
        });
        self.refresh_visible();
    }

    /// Re-apply the facet filters and reset the list to the top.
    pub fn refresh_visible(&mut self) {
        self.table = None;
        if let Some(results) = self.results.as_mut() {
            let files = &results.outcome.files;
            results.facets = Facets::new(files, &self.facet_filter);
            results.visible = (0..files.len())
                .filter(|&index| self.facet_filter.matches(&files[index]))
                .collect();
        }
        self.scroll.reset();
    }
}

impl SearchApp {
    pub fn tab(&self) -> &SearchTab {
        &self.tabs[self.active_tab]
    }

    pub fn tab_mut(&mut self) -> &mut SearchTab {
        &mut self.tabs[self.active_tab]
    }

    /// A tab showing `query`, not yet searched.
    pub fn create_tab(&mut self, query: SearchQuery) -> SearchTab {
        self.next_tab_id += 1;
        SearchTab {
            id: self.next_tab_id,
            search_input: TextField::new(query.pattern),
            path_input: TextField::new(query.path_filter),
            case_sensitive: query.case_sensitive,
            whole_word: query.whole_word,
            regex: query.regex,
            results: None,
            query_error: None,
            searching: false,
            facet_filter: FacetFilter::default(),
            expanded: HashSet::new(),
            scroll: ListScroll::new(),
            search_task: None,
            search_cancel: Arc::new(AtomicBool::new(false)),
            stale: true,
            preview: None,
            preview_open: false,
            history: History::default(),
            scroll_on_results: None,
            view: ResultsView::default(),
            table: None,
        }
    }

    /// Open an empty tab after the current one and show it.
    pub fn open_tab(&mut self, cx: &mut Context<Self>) {
        let tab = self.create_tab(SearchQuery::default());
        self.tabs.insert(self.active_tab + 1, tab);
        self.activate_tab(self.active_tab + 1, cx);
    }

    /// Close a tab. The last one is emptied instead, so a window always has
    /// somewhere to type.
    pub fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            let tab = self.tab_mut();
            tab.cancel();
            tab.history = History::default();
            tab.search_input.set("");
            tab.path_input.set("");
            self.run_search(false, cx);
            // A fresh start: nothing to go back to.
            self.set_page(Page::Search, cx);
            return;
        }
        let mut tab = self.tabs.remove(index);
        tab.cancel();
        let active = if index < self.active_tab || self.active_tab == self.tabs.len() {
            self.active_tab - 1
        } else {
            self.active_tab
        };
        // Show the new active tab even if it kept its index.
        self.active_tab = active;
        self.activate_tab(active, cx);
    }

    pub fn activate_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        if index != self.active_tab {
            // The repositories page shows no tabs: this tab goes back to its
            // search first, a step it can come back from.
            self.show_search(cx);
        }
        self.active_tab = index;
        self.show_table_if_wanted(cx);
        if self.tab().stale {
            self.run_search(false, cx);
        }
        self.set_page(Page::Search, cx);
        Windows::save(cx);
    }

    /// Step through the tabs, wrapping around.
    pub fn cycle_tab(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.tabs.len();
        let index = if forward {
            (self.active_tab + 1) % count
        } else {
            (self.active_tab + count - 1) % count
        };
        self.activate_tab(index, cx);
    }

    /// The queries of every tab, for the session.
    pub fn tab_queries(&self) -> Vec<SearchQuery> {
        self.tabs.iter().map(|tab| tab.query()).collect()
    }
}
