//! What the app knows and does, without any view. Views read these entities
//! in their bindings and call their methods from event handlers.
//!
//! The modules mirror `src/ui` of the GPUI edition, minus the rendering.

pub mod app;
#[cfg(test)]
mod bench;
pub mod commands;
pub mod devtools;
pub mod field;
pub mod frames;
pub mod history;
pub mod hub;
pub mod manager;
pub mod preview;
pub mod remote;
pub mod repos;
pub mod scroll;
pub mod table;
pub mod tabs;
pub mod tasks;
pub mod toasts;
pub mod updates;
pub mod windows;
pub mod workspace;

use std::path::PathBuf;

use crate::entity::App;
use dowse::ipc::Incoming;
use dowse::launch::Command;

/// Make the services every window shares.
pub fn init(config_root: PathBuf, cx: &mut App) {
    frames::Frames::init(cx);
    windows::Windows::init(config_root, cx);
    tasks::TaskHub::init(cx);
    updates::UpdateHub::init(cx);
    remote::Remote::init(cx);
    devtools::init(cx);
}

/// Restore the last session's windows and carry out `command`, then carry
/// out the commands later launches forward and answer the command line.
pub fn start(command: Command, incoming: async_channel::Receiver<Incoming>, cx: &mut App) {
    windows::Windows::start(command, cx);
    cx.spawn(async move |cx| {
        while let Ok(message) = incoming.recv().await {
            cx.update(|cx| match message {
                Incoming::Launch(command) => windows::Windows::forwarded(command, cx),
                Incoming::Request(request, reply) => remote::handle(request, reply, cx),
            });
        }
    })
    .detach();
}
