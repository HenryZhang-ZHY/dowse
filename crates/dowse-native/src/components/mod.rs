//! The views drawn in Rust, for the pages to place: what follows thousands
//! of lines or rows as they scroll, the boxes whose text the state owns, and
//! the icons.

pub mod field;
pub mod highlight;
pub mod icon;
pub mod preview_text;
pub mod records;
pub mod remotes;
pub mod snippets;
pub mod table;
pub mod ui;

use nsh_core::prelude::*;

use crate::state::app::SearchApp;
use crate::state::windows;
use crate::state::work::act;

/// Which window's state a view shows.
#[derive(Debug, Clone, PartialEq, Props)]
pub struct WindowProps {
    /// The window's number.
    pub window: Prop<u32>,
}

/// A window by its number, small enough to go into every closure of its
/// views. Once it closed it reads as empty and takes nothing.
#[derive(Clone, Copy)]
pub struct Win(usize);

impl Win {
    fn app(self) -> Option<SearchApp> {
        windows().app(self.0)
    }

    /// Read the state, in a binding.
    pub fn get<R: Default>(self, f: impl FnOnce(SearchApp) -> R) -> R {
        self.app().map(f).unwrap_or_default()
    }

    /// Change the state, from a handler.
    pub fn act(self, f: impl FnOnce(SearchApp)) {
        act(|| {
            if let Some(app) = self.app() {
                f(app);
            }
        });
    }
}

/// `draw` of the window's state, or nothing once it closed.
fn of_window<E: IntoElement>(window: Prop<u32>, draw: impl FnOnce(Win) -> E) -> AnyElement {
    let win = Win(window.get_untracked() as usize);
    match win.app() {
        Some(_) => draw(win).into_element(),
        None => view().into_element(),
    }
}

/// Whether a press asks for the other thing a press can do: with Control, or
/// Command on macOS.
fn secondary(event: &PressEvent) -> bool {
    let modifiers = &event.modifiers;
    if cfg!(target_os = "macos") {
        modifiers.cmd
    } else {
        modifiers.ctrl
    }
}
