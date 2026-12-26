//! What the windows show. A view reads the state in its bindings and calls
//! the state's methods from its handlers; it keeps nothing of its own but
//! what is only about looks.

mod commands;
mod devtools;
mod dialogs;
mod header;
mod highlight;
mod main_menu;
mod palette;
mod preview;
mod repos;
mod results;
mod root;
mod scope;
mod sidebar;
mod status;
mod table;
mod tabs;
mod updates;
mod welcome;
mod window;

pub use root::{App, Start, prepare};

use nsh_core::prelude::*;

use crate::entity::{self, Context, Entity, look};
use crate::state::app::SearchApp;

/// The window's state, small enough to go into every closure of its views.
#[derive(Clone, Copy)]
pub struct Win(Stored<Entity<SearchApp>>);

impl Win {
    pub fn new(app: Entity<SearchApp>) -> Self {
        Self(stored(app))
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
        self.0.get().act(f)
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
