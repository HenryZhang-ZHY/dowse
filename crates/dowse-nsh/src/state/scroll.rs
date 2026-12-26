//! Where a virtualized list is scrolled to, owned by the state so going back
//! to a search finds its place again.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::prelude::{Owner, Signal, signal};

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

/// A clone is the same list's scroll.
#[derive(Clone)]
pub struct ListScroll {
    top: Rc<Cell<ListOffset>>,
    /// The latest place asked for, with a count that tells two requests for
    /// the same place apart.
    request: Signal<(u64, Option<ScrollTo>)>,
}

impl ListScroll {
    pub fn new() -> Self {
        Self {
            top: Rc::default(),
            request: Owner::detached().run(|| signal((0, None))),
        }
    }

    pub fn top(&self) -> ListOffset {
        self.top.get()
    }

    /// The view says where the list is.
    pub fn set_top(&self, top: ListOffset) {
        self.top.set(top);
    }

    pub fn reset(&self) {
        self.scroll_to(ListOffset::default());
    }

    pub fn scroll_to(&self, top: ListOffset) {
        self.top.set(top);
        self.ask(ScrollTo::Top(top));
    }

    pub fn reveal(&self, index: usize) {
        self.ask(ScrollTo::Reveal(index));
    }

    fn ask(&self, to: ScrollTo) {
        self.request.update(|(count, place)| {
            *count += 1;
            *place = Some(to);
        });
    }

    pub fn request(&self) -> (u64, Option<ScrollTo>) {
        self.request.get()
    }
}

impl Default for ListScroll {
    fn default() -> Self {
        Self::new()
    }
}
