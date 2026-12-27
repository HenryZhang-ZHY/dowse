//! The app as a whole: starting it, its windows, and its commands.

use std::path::PathBuf;
use std::sync::Mutex;

use nsh_core::desktop::QuitMode;
use nsh_core::element::desktop::set_quit_mode;
use nsh_core::prelude::*;

use crate::components::highlight;
use crate::components::ui::theme;
use crate::entity::{act, look};
use crate::state::commands::Cmd;
use crate::state::frames::{FrameId, Frames};
use crate::state::windows::Windows;
use crate::state::{self, devtools};
use crate::system;
use dowse_core::ipc::Incoming;
use dowse_core::launch::Command;

/// What the app starts with.
pub struct Start {
    pub config_root: PathBuf,
    pub command: Command,
    pub incoming: async_channel::Receiver<Incoming>,
}

/// Set before the app runs; the pages, which start it, know nothing of
/// command lines.
static START: Mutex<Option<Start>> = Mutex::new(None);

pub fn prepare(start: Start) {
    *START.lock().expect("no thread panics holding it") = Some(start);
}

/// The app's windows, commands and name.
#[module]
pub struct Shell;

/// A window to show.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct Frame {
    /// The search window's number, or 0 for the developer tools.
    pub window: u32,
    /// How many windows were open before it, which it goes beside.
    pub slot: u32,
    /// Counts the requests to bring it to the front.
    pub focus: u32,
}

/// A command with keys of its own.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct Binding {
    pub command: Cmd,
    /// The keystrokes that run it.
    pub keys: Vec<String>,
    /// How the first of them reads on this machine.
    pub shortcut: String,
    /// It goes on while the key is held.
    pub repeats: bool,
}

/// What the app says of itself.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct About {
    pub version: String,
    pub description: String,
    /// Where its source is.
    pub repository: String,
    /// The font of code, paths and logs.
    pub mono: String,
}

#[module]
impl Shell {
    /// Starts the app: its settings, the last session's windows, and what
    /// the command line asked for. Gives the windows to show.
    pub fn start(_cx: &mut ModuleCx) -> Memo<Vec<Frame>> {
        let start = START.lock().expect("no thread panics holding it").take();
        if let Some(start) = start {
            // The state decides when the app quits: with no windows open it
            // may keep running for the command line.
            set_quit_mode(QuitMode::Explicit);
            std::thread::spawn(highlight::warm_up);
            act(|cx| {
                state::init(start.config_root, cx);
                state::start(start.command, start.incoming, cx);
            });
        }
        super::kept(|| {
            look(|cx| {
                let frames = Frames::global(cx);
                let frames = frames.read(cx);
                frames
                    .all()
                    .iter()
                    .map(|frame| Frame {
                        window: match frame.id {
                            FrameId::Search(id) => id as u32,
                            FrameId::DevTools => 0,
                        },
                        slot: frame.slot as u32,
                        focus: frame.focus,
                    })
                    .collect()
            })
        })
    }

    /// The window was closed; 0 is the developer tools.
    pub fn closed(window: u32, _cx: &mut ModuleCx) {
        act(|cx| match window {
            0 => devtools::closed(cx),
            window => Windows::closed(window as usize, cx),
        });
    }

    /// The commands with keys.
    pub fn bindings(_cx: &mut ModuleCx) -> Vec<Binding> {
        Cmd::KEYED
            .into_iter()
            .map(|command| Binding {
                command,
                keys: command.keys().iter().map(|keys| keys.to_string()).collect(),
                shortcut: command.shortcut().unwrap_or_default(),
                repeats: command.repeats(),
            })
            .collect()
    }

    /// The app's name, version and home.
    pub fn about() -> About {
        About {
            version: dowse_core::app::VERSION.into(),
            description: dowse_core::app::DESCRIPTION.into(),
            repository: dowse_core::app::REPOSITORY.into(),
            mono: theme::MONO.into(),
        }
    }

    /// Opens `url` in the browser.
    pub fn browse(url: String, _cx: &mut ModuleCx) {
        system::browse(url);
    }

    /// Takes a workspace file off the recent list.
    pub fn forget_recent(file: String, _cx: &mut ModuleCx) {
        act(|cx| Windows::forget_recent(&PathBuf::from(file), cx));
    }
}
