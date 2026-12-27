//! The text of an input box, owned by the state so it outlives the box.

use nsh_core::prelude::{Signal, Stored, signal, stored};

/// What an input box shows and whether it should take the keyboard.
#[derive(Clone, Copy)]
pub struct TextField {
    value: Signal<String>,
    /// Counts the requests to focus the box, so one made before the box is
    /// shown still reaches it.
    focus: Signal<u64>,
    /// The latest of those requests that a box carried out.
    handled: Stored<u64>,
    focused: Stored<bool>,
}

impl PartialEq for TextField {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl TextField {
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: signal(value.into()),
            focus: signal(0),
            handled: stored(0),
            focused: stored(false),
        }
    }

    pub fn value(self) -> String {
        self.value.get()
    }

    pub fn is_blank(self) -> bool {
        self.value.with(|value| value.trim().is_empty())
    }

    pub fn set(self, value: impl Into<String>) {
        self.value.set(value.into());
    }

    /// Give the box the keyboard, now or once it is shown.
    pub fn focus(self) {
        self.focus.update(|count| *count += 1);
    }

    /// Whether the box should take the keyboard now, for a request no box
    /// carried out yet. In a binding, it is asked again at the next request.
    pub fn take_focus_request(self) -> bool {
        let count = self.focus.get();
        self.handled.replace(count) < count
    }

    pub fn is_focused(self) -> bool {
        self.focused.get()
    }

    /// The box says whether it has the keyboard, maybe as it goes along with
    /// this.
    pub fn set_focused(self, focused: bool) {
        self.focused.try_with(|value| *value = focused);
    }

    pub fn signal(self) -> Signal<String> {
        self.value
    }
}
