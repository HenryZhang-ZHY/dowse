//! The text of an input box, owned by the state so it outlives the box.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::prelude::{Owner, Signal, signal};

/// What an input box shows and whether it should take the keyboard. A clone
/// is the same field.
#[derive(Clone)]
pub struct TextField {
    value: Signal<String>,
    /// Counts the requests to focus the box, so one made before the box is
    /// shown still reaches it.
    focus: Signal<u64>,
    /// The latest of those requests that a box carried out.
    handled: Rc<Cell<u64>>,
    focused: Rc<Cell<bool>>,
}

impl PartialEq for TextField {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl TextField {
    pub fn new(value: impl Into<String>) -> Self {
        Owner::detached().run(|| Self {
            value: signal(value.into()),
            focus: signal(0),
            handled: Rc::default(),
            focused: Rc::default(),
        })
    }

    pub fn value(&self) -> String {
        self.value.get()
    }

    pub fn is_blank(&self) -> bool {
        self.value.with(|value| value.trim().is_empty())
    }

    pub fn set(&self, value: impl Into<String>) {
        self.value.set(value.into());
    }

    /// Give the box the keyboard, now or once it is shown.
    pub fn focus(&self) {
        self.focus.update(|count| *count += 1);
    }

    /// Whether the box should take the keyboard now, for a request no box
    /// carried out yet. In a binding, it is asked again at the next request.
    pub fn take_focus_request(&self) -> bool {
        let count = self.focus.get();
        self.handled.replace(count) < count
    }

    pub fn is_focused(&self) -> bool {
        self.focused.get()
    }

    pub fn set_focused(&self, focused: bool) {
        self.focused.set(focused);
    }

    pub fn signal(&self) -> Signal<String> {
        self.value
    }
}
