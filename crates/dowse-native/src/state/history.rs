//! Back and Forward: each tab remembers what it showed, as a browser tab
//! remembers pages: its searches, with their filters and the file being
//! previewed, and the repositories page.
//! Typing changes the search being shown; it becomes a step of its own once
//! it settles: after a pause, on Enter, or once a result is previewed or
//! filtered. A different query after that starts the next step. Going to the
//! repositories page and leaving it, other than by Back or Forward, is a step
//! too. That page shows no tabs, so switching tabs leaves it for the search.

use std::time::Duration;

use nsh_core::prelude::*;

use crate::state::app::{Page, SearchApp};
use crate::state::preview::PreviewFile;
use crate::state::scroll::ListOffset;
use crate::state::tabs::SearchTab;
use crate::state::work::act;
use dowse_core::engine::facets::FacetFilter;
use dowse_core::engine::query::SearchQuery;

/// A query that stays this long counts as a step.
const SETTLE_AFTER: Duration = Duration::from_millis(1000);
/// Steps kept each way.
const MAX_STEPS: usize = 100;

/// Something a tab showed, to go back or forward to.
#[derive(Clone)]
enum Entry {
    Search(Visit),
    Repositories,
}

/// One search as a tab showed it.
#[derive(Clone)]
struct Visit {
    query: SearchQuery,
    facet_filter: FacetFilter,
    preview: Option<PreviewSpot>,
    preview_open: bool,
    /// How far the results were scrolled.
    scroll: ListOffset,
}

/// The file a preview showed, and where.
#[derive(Clone)]
struct PreviewSpot {
    file: PreviewFile,
    line: usize,
    /// Known once the file is loaded.
    offset: Option<usize>,
}

impl Visit {
    /// `tab` as it is now, for `query`.
    fn of(tab: SearchTab, query: SearchQuery) -> Self {
        let preview = tab.preview;
        Self {
            query,
            facet_filter: tab.facet_filter.get(),
            preview: preview.file.get().map(|file| PreviewSpot {
                file,
                line: preview.current_line(),
                offset: preview.loaded().map(|_| preview.current_offset()),
            }),
            preview_open: tab.preview_open.get(),
            scroll: tab.scroll.top(),
        }
    }
}

#[derive(Clone, Default)]
pub struct History {
    back: Vec<Entry>,
    forward: Vec<Entry>,
    /// The query shown, once it has settled.
    settled: Option<SearchQuery>,
    /// The query waiting to settle.
    waiting: Option<SearchQuery>,
}

impl History {
    /// Go on from `entry`, which becomes the step to go back to.
    fn step_from(&mut self, entry: Entry) {
        push(&mut self.back, entry);
        self.forward.clear();
    }

    /// Take the last step back, or forward, leaving `here` the other way.
    fn step(&mut self, back: bool, here: Entry) -> Option<Entry> {
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        let target = from.pop()?;
        push(to, here);
        Some(target)
    }
}

fn push(steps: &mut Vec<Entry>, entry: Entry) {
    if steps.len() == MAX_STEPS {
        steps.remove(0);
    }
    steps.push(entry);
}

impl SearchApp {
    pub fn can_go_back(self) -> bool {
        self.tab().history.with(|history| !history.back.is_empty())
    }

    pub fn can_go_forward(self) -> bool {
        self.tab()
            .history
            .with(|history| !history.forward.is_empty())
    }

    pub fn back_tooltip(self) -> &'static str {
        self.tab()
            .history
            .with(|history| match history.back.last() {
                Some(Entry::Repositories) => "Back to the repositories (Alt+Left)",
                _ => "Back to the previous search (Alt+Left)",
            })
    }

    pub fn forward_tooltip(self) -> &'static str {
        self.tab()
            .history
            .with(|history| match history.forward.last() {
                Some(Entry::Repositories) => "Forward to the repositories (Alt+Right)",
                _ => "Forward to the next search (Alt+Right)",
            })
    }

    /// What the current tab shows, as a step to come back to.
    fn here(self) -> Entry {
        match self.page.get() {
            Page::Repositories => Entry::Repositories,
            Page::Search => Entry::Search(Visit::of(self.tab(), self.tab().query())),
        }
    }

    /// The current tab is about to show `page` instead of another: what it
    /// shows now becomes the step to go back to.
    pub fn note_page(self, page: Page) {
        if page != self.page.get() {
            let here = self.here();
            self.tab().history.update(|history| history.step_from(here));
        }
    }

    /// The current search is about to show something else worth coming back
    /// from, such as other filters: once settled, it becomes the step to go
    /// back to. Before that, the change is part of the step being typed.
    pub fn note_view(self) {
        let tab = self.tab();
        let query = tab.query();
        if tab
            .history
            .with(|history| history.settled.as_ref() == Some(&query))
        {
            let visit = Visit::of(tab, query);
            tab.history
                .update(|history| history.step_from(Entry::Search(visit)));
        }
    }

    /// Forget every tab's steps, as when the workspace changes. Back still
    /// leaves the repositories page for the search.
    pub fn forget_history(self) {
        for tab in self.tabs.get() {
            tab.history.set(History::default());
            tab.settling.stop();
        }
        if self.page.get() == Page::Repositories {
            let tab = self.tab();
            let visit = Visit::of(tab, tab.query());
            tab.history
                .update(|history| history.back.push(Entry::Search(visit)));
        }
    }

    /// The current tab is about to search for `query`: when it replaces a
    /// settled search, that search becomes the step to go back to.
    pub fn note_search(self, query: &SearchQuery) {
        let tab = self.tab();
        if let Some(settled) = tab.history.with(|history| history.settled.clone()) {
            if settled == *query {
                return;
            }
            let visit = (!settled.is_empty()).then(|| Visit::of(tab, settled));
            tab.history.update(|history| {
                history.settled = None;
                if let Some(visit) = visit {
                    history.step_from(Entry::Search(visit));
                }
            });
        }
        // Searching again for the same query, as when an index changes under
        // it, keeps waiting from the first time.
        if tab
            .history
            .with(|history| history.waiting.as_ref() == Some(query))
        {
            return;
        }
        tab.settling.stop();
        let waiting = (!query.is_empty()).then(|| query.clone());
        tab.history
            .update(|history| history.waiting = waiting.clone());
        let Some(query) = waiting else {
            return;
        };
        tab.settling.start(async move {
            timer(SETTLE_AFTER).await;
            act(|| {
                if tab.query() == query {
                    tab.history.update(|history| history.settled = Some(query));
                }
            });
        });
    }

    /// The current search counts as a step now, without waiting for a pause.
    pub fn settle_search(self) {
        let tab = self.tab();
        let query = tab.query();
        tab.settling.stop();
        tab.history.update(|history| {
            history.waiting = None;
            if !query.is_empty() {
                history.settled = Some(query);
            }
        });
    }

    pub fn go_back(self) {
        self.step_history(true);
    }

    pub fn go_forward(self) {
        self.step_history(false);
    }

    fn step_history(self, back: bool) {
        let here = self.here();
        let mut target = None;
        self.tab()
            .history
            .update(|history| target = history.step(back, here));
        match target {
            Some(Entry::Search(visit)) => self.restore(visit),
            Some(Entry::Repositories) => self.set_page(Page::Repositories),
            None => {}
        }
    }

    /// Show `visit` in the current tab again.
    fn restore(self, visit: Visit) {
        let tab = self.tab();
        let Visit { query, scroll, .. } = visit;
        tab.case_sensitive.set(query.case_sensitive);
        tab.whole_word.set(query.whole_word);
        tab.regex.set(query.regex);
        tab.search_input.set(query.pattern.clone());
        tab.path_input.set(query.path_filter.clone());
        tab.facet_filter.set(visit.facet_filter);
        tab.preview.close();
        // Settled already, so searching for it again is no new step.
        self.settle_search();
        tab.scroll_on_results.replace(Some((query, scroll)));
        if let Some(spot) = visit.preview {
            self.preview_hit(spot.file, spot.line);
            if let Some(offset) = spot.offset {
                tab.preview.select_match(offset);
            }
        }
        tab.preview_open.set(visit.preview_open);
        self.run_search(false);
        self.set_page(Page::Search);
    }
}

#[cfg(test)]
mod tests;
