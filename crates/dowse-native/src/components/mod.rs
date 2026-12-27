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

use crate::entity::{self, Context, Entity, act, look};
use crate::state::app::SearchApp;
use crate::state::windows::Windows;

/// Which window's state a view shows.
#[derive(Debug, Clone, PartialEq, Props)]
pub struct WindowProps {
    /// The window's number.
    pub window: Prop<u32>,
}

/// The window's state, small enough to go into every closure of its views.
#[derive(Clone, Copy)]
pub struct Win(Stored<Entity<SearchApp>>);

impl Win {
    /// The state of the window `number`, unless it closed.
    fn open(number: u32) -> Option<Self> {
        let app = look(|cx| Windows::app(number as usize, cx))?;
        Some(Self(stored(app)))
    }

    /// Read the state, in a binding.
    pub fn get<R>(self, f: impl FnOnce(&SearchApp) -> R) -> R {
        self.0.get().get(f)
    }

    /// Read the state with what it shares with other windows, in a binding.
    pub fn look<R>(self, f: impl FnOnce(&SearchApp, &entity::App) -> R) -> R {
        let app = self.0.get();
        look(|cx| app.get(|app| f(app, cx)))
    }

    /// Change the state, from a handler.
    pub fn act<R>(self, f: impl FnOnce(&mut SearchApp, &mut Context<SearchApp>) -> R) -> R {
        let app = self.0.get();
        act(|cx| app.update(cx, f))
    }
}

/// `draw` of the window's state, or nothing once it closed.
fn of_window<E: IntoElement>(window: Prop<u32>, draw: impl FnOnce(Win) -> E) -> AnyElement {
    match Win::open(window.get_untracked()) {
        Some(win) => draw(win).into_element(),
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
