//! Back and Forward: each tab remembers what it showed, as a browser tab
//! remembers pages: its searches, with their filters and the file being
//! previewed, and the repositories page.
//! Typing changes the search being shown; it becomes a step of its own once
//! it settles: after a pause, on Enter, or once a result is previewed or
//! filtered. A different query after that starts the next step. Going to the
//! repositories page and leaving it, other than by Back or Forward, is a step
//! too. That page shows no tabs, so switching tabs leaves it for the search.

use std::sync::Arc;
use std::time::Duration;

use crate::entity::*;

use crate::state::app::{Page, SearchApp};
use crate::state::preview::PreviewState;
use crate::state::scroll::ListOffset;
use crate::state::tabs::SearchTab;
use dowse_core::engine::facets::FacetFilter;
use dowse_core::engine::query::SearchQuery;
use dowse_core::engine::repo::RepoInfo;

/// A query that stays this long counts as a step.
const SETTLE_AFTER: Duration = Duration::from_millis(1000);
/// Steps kept each way.
const MAX_STEPS: usize = 100;

/// Something a tab showed, to go back or forward to.
enum Entry {
    Search(Visit),
    Repositories,
}

/// One search as a tab showed it.
struct Visit {
    query: SearchQuery,
    facet_filter: FacetFilter,
    preview: Option<PreviewSpot>,
    preview_open: bool,
    /// How far the results were scrolled.
    scroll: ListOffset,
}

/// The file a preview showed, and where.
struct PreviewSpot {
    repo: Arc<RepoInfo>,
    path: String,
    language: Option<&'static str>,
    line: usize,
    offset: Option<usize>,
}

impl Visit {
    /// `tab` as it is now, for `query`.
    fn of(tab: &SearchTab, query: SearchQuery) -> Self {
        Self {
            query,
            facet_filter: tab.facet_filter.clone(),
            preview: tab.preview.as_ref().map(|preview| PreviewSpot {
                repo: preview.repo.clone(),
                path: preview.path.clone(),
                language: preview.language,
                line: preview.current_line(),
                offset: matches!(&preview.state, PreviewState::Ready(_))
                    .then(|| preview.current_offset()),
            }),
            preview_open: tab.preview_open,
            scroll: tab.scroll.top(),
        }
    }
}

#[derive(Default)]
pub struct History {
    back: Vec<Entry>,
    forward: Vec<Entry>,
    /// The query shown, once it has settled.
    settled: Option<SearchQuery>,
    /// The query waiting to settle, and the wait.
    settle_task: Option<(SearchQuery, Task<()>)>,
}

impl History {
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

fn push(steps: &mut Vec<Entry>, entry: Entry) {
    if steps.len() == MAX_STEPS {
        steps.remove(0);
    }
    steps.push(entry);
}

impl SearchApp {
    pub fn can_go_back(&self) -> bool {
        self.tab().history.can_go_back()
    }

    pub fn can_go_forward(&self) -> bool {
        self.tab().history.can_go_forward()
    }

    pub fn back_tooltip(&self) -> &'static str {
        match self.tab().history.back.last() {
            Some(Entry::Repositories) => "Back to the repositories (Alt+Left)",
            _ => "Back to the previous search (Alt+Left)",
        }
    }

    pub fn forward_tooltip(&self) -> &'static str {
        match self.tab().history.forward.last() {
            Some(Entry::Repositories) => "Forward to the repositories (Alt+Right)",
            _ => "Forward to the next search (Alt+Right)",
        }
    }

    /// What the current tab shows, as a step to come back to.
    fn here(&self) -> Entry {
        match self.page {
            Page::Repositories => Entry::Repositories,
            Page::Search => Entry::Search(Visit::of(self.tab(), self.tab().query())),
        }
    }

    /// The current tab is about to show `page` instead of another: what it
    /// shows now becomes the step to go back to.
    pub fn note_page(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        let here = self.here();
        let history = &mut self.tab_mut().history;
        push(&mut history.back, here);
        history.forward.clear();
    }

    /// The current search is about to show something else worth coming back
    /// from, such as other filters: once settled, it becomes the step to go
    /// back to. Before that, the change is part of the step being typed.
    pub fn note_view(&mut self) {
        let query = self.tab().query();
        if self.tab().history.settled.as_ref() != Some(&query) {
            return;
        }
        let visit = Visit::of(self.tab(), query);
        let history = &mut self.tab_mut().history;
        push(&mut history.back, Entry::Search(visit));
        history.forward.clear();
    }

    /// Forget every tab's steps, as when the workspace changes. Back still
    /// leaves the repositories page for the search.
    pub fn forget_history(&mut self) {
        for tab in &mut self.tabs {
            tab.history = History::default();
        }
        if self.page == Page::Repositories {
            let visit = Visit::of(self.tab(), self.tab().query());
            self.tab_mut().history.back.push(Entry::Search(visit));
        }
    }

    /// The current tab is about to search for `query`: when it replaces a
    /// settled search, that search becomes the step to go back to.
    pub fn note_search(&mut self, query: &SearchQuery, cx: &mut Context<Self>) {
        let tab = self.tab_mut();
        if tab
            .history
            .settled
            .as_ref()
            .is_some_and(|settled| settled != query)
        {
            let settled = tab.history.settled.take().unwrap_or_default();
            if !settled.is_empty() {
                let visit = Visit::of(tab, settled);
                push(&mut tab.history.back, Entry::Search(visit));
                tab.history.forward.clear();
            }
        }
        if tab.history.settled.is_some() {
            return;
        }
        if query.is_empty() {
            tab.history.settle_task = None;
            return;
        }
        // Searching again for the same query, as when an index changes under
        // it, keeps waiting from the first time.
        if tab
            .history
            .settle_task
            .as_ref()
            .is_some_and(|(waiting, _)| waiting == query)
        {
            return;
        }
        let (tab_id, waiting, query) = (tab.id, query.clone(), query.clone());
        let task = cx.spawn(async move |this, cx| {
            cx.timer(SETTLE_AFTER).await;
            this.update(cx, |this, _| {
                let Some(index) = this.tabs.iter().position(|tab| tab.id == tab_id) else {
                    return;
                };
                if this.tabs[index].query() == query {
                    this.tabs[index].history.settled = Some(query);
                }
            })
            .ok();
        });
        self.tab_mut().history.settle_task = Some((waiting, task));
    }

    /// The current search counts as a step now, without waiting for a pause.
    pub fn settle_search(&mut self) {
        let query = self.tab().query();
        let history = &mut self.tab_mut().history;
        history.settle_task = None;
        if !query.is_empty() {
            history.settled = Some(query);
        }
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        self.step_history(true, cx);
    }

    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        self.step_history(false, cx);
    }

    fn step_history(&mut self, back: bool, cx: &mut Context<Self>) {
        let here = self.here();
        let history = &mut self.tab_mut().history;
        let (from, to) = if back {
            (&mut history.back, &mut history.forward)
        } else {
            (&mut history.forward, &mut history.back)
        };
        let Some(target) = from.pop() else {
            return;
        };
        push(to, here);
        match target {
            Entry::Search(visit) => self.restore(visit, cx),
            Entry::Repositories => self.set_page(Page::Repositories, cx),
        }
    }

    /// Show `visit` in the current tab again.
    fn restore(&mut self, visit: Visit, cx: &mut Context<Self>) {
        let tab = self.tab_mut();
        tab.case_sensitive = visit.query.case_sensitive;
        tab.whole_word = visit.query.whole_word;
        tab.regex = visit.query.regex;
        tab.facet_filter = visit.facet_filter;
        tab.scroll_on_results = Some((visit.query.clone(), visit.scroll));
        tab.preview = None;
        tab.preview_open = false;
        // Settled already, so searching for it again is no new step.
        tab.history.settled = Some(visit.query.clone());
        tab.history.settle_task = None;
        tab.search_input.set(visit.query.pattern.clone());
        tab.path_input.set(visit.query.path_filter.clone());
        if let Some(spot) = visit.preview {
            self.preview_hit(spot.repo, spot.path, spot.language, spot.line, cx);
            if let Some(offset) = spot.offset
                && let Some(preview) = self.tab_mut().preview.as_mut()
            {
                preview.select_match(offset);
            }
        }
        self.tab_mut().preview_open = visit.preview_open;
        self.run_search(false, cx);
        self.set_page(Page::Search, cx);
    }
}

#[cfg(test)]
mod tests;
