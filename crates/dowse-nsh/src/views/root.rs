//! The app's root. It shows nothing itself: every window is opened by the
//! state, through [`HOST`].

use std::path::PathBuf;
use std::sync::Mutex;

use nsh_core::desktop::QuitMode;
use nsh_core::element::desktop::set_quit_mode;
use nsh_core::prelude::*;

use super::{devtools, highlight, window};
use crate::entity::act;
use crate::state;
use crate::state::windows::Host;
use dowse::ipc::Incoming;
use dowse::launch::Command;

const HOST: Host = Host {
    search: window::open,
    devtools: devtools::open,
};

/// What the app starts with.
pub struct Start {
    pub config_root: PathBuf,
    pub command: Command,
    pub incoming: async_channel::Receiver<Incoming>,
}

/// Set before the app runs; the root, which nsh makes without arguments,
/// takes it.
static START: Mutex<Option<Start>> = Mutex::new(None);

pub fn prepare(start: Start) {
    *START.lock().expect("no thread panics holding it") = Some(start);
}

#[component]
pub fn App() -> impl IntoElement {
    // Once this is over: making the state writes signals, which a component
    // does not do while it is made.
    spawn(async { launch() });
    view()
}

fn launch() {
    let start = START.lock().expect("no thread panics holding it").take();
    let Some(start) = start else { return };
    // The state decides when the app quits: with no windows open it may keep
    // running for the command line.
    set_quit_mode(QuitMode::Explicit);
    std::thread::spawn(highlight::warm_up);
    act(|cx| {
        state::init(start.config_root, HOST, cx);
        state::start(start.command, start.incoming, cx);
    });
}
