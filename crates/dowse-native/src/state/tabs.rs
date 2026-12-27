//! Search tabs: each holds a query, its options and results, so several
//! searches can stay open in a window and be switched between. The
//! repositories and scope belong to the window and are shared by every tab.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use nsh_core::prelude::*;
use regex::Regex;

use crate::state::app::{Page, SearchApp};
use crate::state::field::TextField;
use crate::state::history::History;
use crate::state::preview::Preview;
use crate::state::scroll::{ListOffset, ListScroll};
use crate::state::table::{ResultsTable, ResultsView, Rows, Sort};
use crate::state::windows;
use crate::state::work::{Slot, dispose_after_views};
use dowse_core::engine::facets::{FacetFilter, Facets};
use dowse_core::engine::query::SearchQuery;
use dowse_core::engine::search::{FileMatch, SearchOutcome};

/// Characters of the query shown on a tab.
const TAB_LABEL_CHARS: usize = 24;

#[derive(Clone, Copy)]
pub struct SearchTab {
    /// Stays the same while tabs open and close around it.
    pub id: usize,
    owner: Owner,
    pub search_input: TextField,
    pub path_input: TextField,
    pub case_sensitive: Signal<bool>,
    pub whole_word: Signal<bool>,
    pub regex: Signal<bool>,
    /// What the last search found.
    found: Signal<Option<Found>>,
    pub facet_filter: Signal<FacetFilter>,
    /// What the search found, as far as the facet filters let it through.
    pub results: Memo<Option<Rc<Results>>>,
    pub query_error: Signal<Option<String>>,
    /// A search is running (or waiting for repositories to load).
    pub searching: Signal<bool>,
    /// Files whose every kept line is shown, keyed by [`file_key`].
    pub expanded: Signal<HashSet<String>>,
    pub scroll: ListScroll,
    pub search: Slot,
    /// What is searched changed while the tab was in the background, so it
    /// searches again when shown.
    pub stale: Stored<bool>,
    /// The result file shown beside the results.
    pub preview: Preview,
    /// The preview pane is shown. Previewing a line opens it; the title bar
    /// hides and shows it again, keeping its file, or opens it empty.
    pub preview_open: Signal<bool>,
    /// The searches to go back and forward to.
    pub history: Signal<History>,
    /// The wait for the query to settle.
    pub settling: Slot,
    /// Where to scroll the results once this query's search finishes, as
    /// going back to it does.
    pub scroll_on_results: Stored<Option<(SearchQuery, ListOffset)>>,
    pub view: Signal<ResultsView>,
    /// The results as a table, while they are shown as one.
    pub table: Memo<Option<ResultsTable>>,
    pub sort: Signal<Option<Sort>>,
}

impl PartialEq for SearchTab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// A finished search.
#[derive(Clone)]
pub struct Found {
    pub outcome: Arc<SearchOutcome>,
    /// The line matcher that found them, which the preview marks matches with.
    pub matcher: Regex,
}

/// A finished search and the facet view over it.
pub struct Results {
    pub found: Found,
    pub facets: Facets,
    /// Indexes into `outcome.files` that pass the facet filters.
    pub visible: Vec<usize>,
}

/// Results are the same only as themselves.
impl PartialEq for Results {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Results {
    fn new(found: Found, filter: &FacetFilter) -> Self {
        let files = &found.outcome.files;
        Self {
            facets: Facets::new(files, filter),
            visible: (0..files.len())
                .filter(|&index| filter.matches(&files[index]))
                .collect(),
            found,
        }
    }

    pub fn outcome(&self) -> &Arc<SearchOutcome> {
        &self.found.outcome
    }

    pub fn file(&self, visible_index: usize) -> Option<&FileMatch> {
        let index = *self.visible.get(visible_index)?;
        self.outcome().files.get(index)
    }
}

/// Identifies a result file across repositories.
pub fn file_key(file: &FileMatch) -> String {
    format!("{}\u{0}{}", file.repo.id, file.path)
}

impl SearchTab {
    /// A tab showing `query`, not yet searched.
    fn new(id: usize, query: SearchQuery) -> Self {
        let (_, tab) =
            Owner::detached().run(|| nsh_core::element::create_root(|| Self::make(id, query)));
        tab
    }

    fn make(id: usize, query: SearchQuery) -> Self {
        let found: Signal<Option<Found>> = signal_with(None, SignalEquals::Never);
        let facet_filter = signal(FacetFilter::default());
        let results = computed(move || {
            let found = found.get()?;
            Some(Rc::new(
                facet_filter.with(|filter| Results::new(found, filter)),
            ))
        });
        let view = signal(ResultsView::default());
        let sort = signal(None);
        let rows = computed(move || match view.get() {
            ResultsView::Snippets => None,
            ResultsView::Table => results.get().map(|results| Rc::new(Rows::new(&results))),
        });
        Self {
            id,
            owner: Owner::current(),
            search_input: TextField::new(query.pattern),
            path_input: TextField::new(query.path_filter),
            case_sensitive: signal(query.case_sensitive),
            whole_word: signal(query.whole_word),
            regex: signal(query.regex),
            found,
            facet_filter,
            results,
            query_error: signal(None),
            searching: signal(false),
            expanded: signal(HashSet::new()),
            scroll: ListScroll::new(),
            search: Slot::new(),
            stale: stored(true),
            preview: Preview::new(),
            preview_open: signal(false),
            history: signal_with(History::default(), SignalEquals::Never),
            settling: Slot::new(),
            scroll_on_results: stored(None),
            view,
            table: computed(move || Some(ResultsTable::new(rows.get()?, sort.get()))),
            sort,
        }
    }

    /// End what the tab runs, and let go of it once nothing shows it.
    pub fn close(self) {
        self.search.stop();
        self.preview.close();
        self.settling.stop();
        dispose_after_views(self.owner);
    }

    pub fn query(self) -> SearchQuery {
        SearchQuery {
            pattern: self.search_input.value(),
            case_sensitive: self.case_sensitive.get(),
            whole_word: self.whole_word.get(),
            regex: self.regex.get(),
            path_filter: self.path_input.value().trim().to_string(),
        }
    }

    /// What the tab strip shows: the query, shortened.
    pub fn label(self) -> String {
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

    /// Show what a search found, or that nothing was searched, from the top.
    pub fn set_found(self, found: Option<Found>) {
        self.expanded.set(HashSet::new());
        self.found.set(found);
        self.back_to_top();
    }

    /// Let other files through the facet filters, from the top.
    pub fn filter(self, change: impl FnOnce(&mut FacetFilter)) {
        self.facet_filter.update(change);
        self.back_to_top();
    }

    fn back_to_top(self) {
        self.sort.set(None);
        self.scroll.reset();
    }
}

impl SearchApp {
    /// The tab shown.
    pub fn tab(self) -> SearchTab {
        let active = self.active_tab.get();
        self.tabs.with(|tabs| tabs[active])
    }

    /// A new tab showing `query`, not yet searched, for the caller to place.
    pub fn create_tab(self, query: SearchQuery) -> SearchTab {
        let id = self.next_tab_id.with(|next| {
            *next += 1;
            *next - 1
        });
        SearchTab::new(id, query)
    }

    /// Open an empty tab after the current one and show it.
    pub fn open_tab(self) {
        let tab = self.create_tab(SearchQuery::default());
        let index = self.active_tab.get() + 1;
        self.tabs.update(|tabs| tabs.insert(index, tab));
        self.activate_tab(index);
    }

    /// Close a tab. The last one is emptied instead, so a window always has
    /// somewhere to type.
    pub fn close_tab(self, index: usize) {
        let count = self.tabs.with(Vec::len);
        if index >= count {
            return;
        }
        if count == 1 {
            let tab = self.tab();
            tab.history.set(History::default());
            tab.settling.stop();
            tab.search_input.set("");
            tab.path_input.set("");
            self.run_search(false);
            // A fresh start: nothing to go back to.
            self.set_page(Page::Search);
            return;
        }
        let tab = self.tabs.with(|tabs| tabs[index]);
        let active = self.active_tab.get();
        // Show the new active tab even if it keeps its index.
        let active = if index < active || active == count - 1 {
            active - 1
        } else {
            active
        };
        self.tabs.update(|tabs| {
            tabs.remove(index);
        });
        self.active_tab.set(active);
        tab.close();
        self.activate_tab(active);
    }

    pub fn activate_tab(self, index: usize) {
        if index >= self.tabs.with(Vec::len) {
            return;
        }
        if index != self.active_tab.get() {
            // The repositories page shows no tabs: this tab goes back to its
            // search first, a step it can come back from.
            self.show_search();
        }
        self.active_tab.set(index);
        if self.tab().stale.get() {
            self.run_search(false);
        }
        self.set_page(Page::Search);
        windows().save();
    }

    /// Step through the tabs, wrapping around.
    pub fn cycle_tab(self, forward: bool) {
        let count = self.tabs.with(Vec::len);
        let step = if forward { 1 } else { count - 1 };
        self.activate_tab((self.active_tab.get() + step) % count);
    }

    /// The queries of every tab, for the session.
    pub fn tab_queries(self) -> Vec<SearchQuery> {
        self.tabs.get().into_iter().map(SearchTab::query).collect()
    }
}

#[cfg(test)]
mod tests;
