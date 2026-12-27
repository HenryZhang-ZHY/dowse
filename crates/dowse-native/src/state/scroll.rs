//! Where a virtualized list is scrolled to, owned by the state so going back
//! to a search finds its place again.

use nsh_core::prelude::{Signal, SignalEquals, Stored, signal_with, stored};

/// The row at the top of a list, and how far into it, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ListOffset {
    pub index: usize,
    pub offset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollTo {
    Top(ListOffset),
    /// Into view, whichever way is shorter.
    Reveal(usize),
}

#[derive(Clone, Copy)]
pub struct ListScroll {
    top: Stored<ListOffset>,
    /// The latest place asked for. Asking for the same one again counts.
    request: Signal<Option<ScrollTo>>,
}

impl PartialEq for ListScroll {
    fn eq(&self, other: &Self) -> bool {
        self.request == other.request
    }
}

impl ListScroll {
    pub fn new() -> Self {
        Self {
            top: stored(ListOffset::default()),
            request: signal_with(None, SignalEquals::Never),
        }
    }

    pub fn top(self) -> ListOffset {
        self.top.get()
    }

    /// The view says where the list is, maybe after its tab closed.
    pub fn set_top(self, top: ListOffset) {
        self.top.try_with(|value| *value = top);
    }

    pub fn reset(self) {
        self.scroll_to(ListOffset::default());
    }

    pub fn scroll_to(self, top: ListOffset) {
        self.top.replace(top);
        self.request.set(Some(ScrollTo::Top(top)));
    }

    pub fn reveal(self, index: usize) {
        self.request.set(Some(ScrollTo::Reveal(index)));
    }

    pub fn request(self) -> Option<ScrollTo> {
        self.request.get()
    }
}
