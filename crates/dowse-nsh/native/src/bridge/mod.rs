//! What the pages read and ask for. Each module gives what it shows as
//! accessors, which follow the state, and takes requests by window. A
//! window that is gone reads as empty and takes nothing, so a page need not
//! know when that happens.

pub mod github;
pub mod palette;
pub mod repositories;
pub mod search;
pub mod shell;
pub mod tasks;
pub mod tools;
pub mod updates;

use nsh_core::prelude::*;

use crate::entity::{App, Context, act, look};
use crate::state::app::SearchApp;
use crate::state::windows::Windows;

/// What the window shows of the app, following it.
fn view<T: Default + Clone + PartialEq + 'static>(
    window: u32,
    read: impl Fn(&SearchApp, &App) -> T + 'static,
) -> Memo<T> {
    kept(move || {
        look(|cx| {
            Windows::app(window as usize, cx)
                .map(|app| read(&app.read(cx), cx))
                .unwrap_or_default()
        })
    })
}

/// A value that follows the state for as long as a page holds it, whichever
/// call made it.
fn kept<T: Clone + PartialEq + 'static>(read: impl Fn() -> T + 'static) -> Memo<T> {
    Owner::detached().run(|| computed(read))
}

/// Change the window's state.
fn ask(window: u32, f: impl FnOnce(&mut SearchApp, &mut Context<SearchApp>)) {
    act(|cx| {
        if let Some(app) = Windows::app(window as usize, cx) {
            app.update(cx, f);
        }
    });
}
