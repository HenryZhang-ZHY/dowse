//! What the app knows and does, without any view. Views read it in their
//! bindings and change it from event handlers.
//!
//! What changes on its own is a signal of its own, so a binding follows only
//! what it reads. The types that hold them are small handles to copy into
//! any closure or task; their values live as long as the owner they were
//! made under: a window, a tab, or for the services the whole app.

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
pub mod work;
pub mod workspace;

use std::path::PathBuf;

use nsh_core::prelude::{Owner, global};

use dowse_core::engine::config::ConfigDir;
use dowse_core::ipc::Incoming;
use dowse_core::launch::Command;

use devtools::DevToolsWindow;
use frames::Frames;
use hub::RepoHub;
use remote::Remote;
use tasks::TaskHub;
use updates::UpdateHub;
use windows::Windows;
use work::{act, spawn_detached};

/// What every window shares.
#[derive(Clone, Copy)]
struct Services {
    frames: Frames,
    hub: RepoHub,
    windows: Windows,
    tasks: TaskHub,
    updates: UpdateHub,
    remote: Remote,
    devtools: DevToolsWindow,
}

fn services() -> Services {
    global::<Option<Services>>()
        .get_untracked()
        .expect("the app started")
}

pub fn frames() -> Frames {
    services().frames
}

pub fn hub() -> RepoHub {
    services().hub
}

pub fn windows() -> Windows {
    services().windows
}

pub fn tasks() -> TaskHub {
    services().tasks
}

pub fn updates() -> UpdateHub {
    services().updates
}

pub fn remote() -> Remote {
    services().remote
}

pub fn devtools() -> DevToolsWindow {
    services().devtools
}

/// Make the services every window shares.
pub fn init(config_root: PathBuf) {
    let config = ConfigDir::new(config_root);
    let services = Owner::detached().run(|| {
        let (hub, errors) = RepoHub::new(&config);
        Services {
            frames: Frames::new(),
            hub,
            tasks: TaskHub::new(&hub.settings().tasks),
            updates: UpdateHub::new(&config),
            windows: Windows::new(config, errors),
            remote: Remote::new(),
            devtools: DevToolsWindow::new(),
        }
    });
    global().set(Some(services));
}

/// Restore the last session's windows and carry out `command`, then carry
/// out the commands later launches forward and answer the command line.
pub fn start(command: Command, incoming: async_channel::Receiver<Incoming>) {
    windows().start(command);
    spawn_detached(async move {
        while let Ok(message) = incoming.recv().await {
            act(|| match message {
                Incoming::Launch(command) => windows().forwarded(command),
                Incoming::Request(request, reply) => remote::handle(request, reply),
            });
        }
    });
}
