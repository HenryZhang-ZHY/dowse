//! Short messages shown over a window for a few seconds.

use std::time::Duration;

use nsh_core::prelude::{Owner, Signal, Stored, signal, spawn, stored, timer};

const INFO_TIME: Duration = Duration::from_secs(5);
/// Errors say what to do about them, which takes longer to read.
const ERROR_TIME: Duration = Duration::from_secs(12);
/// Older messages make room for newer ones.
const MAX_SHOWN: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub error: bool,
    pub text: String,
}

#[derive(Clone, Copy)]
pub struct Toasts {
    owner: Owner,
    next_id: Stored<u64>,
    /// The messages shown, oldest first.
    pub shown: Signal<Vec<Toast>>,
}

impl Toasts {
    pub fn new() -> Self {
        Self {
            owner: Owner::current(),
            next_id: stored(1),
            shown: signal(Vec::new()),
        }
    }

    pub fn push(self, text: String, error: bool) {
        let id = self.next_id.with(|next| {
            *next += 1;
            *next - 1
        });
        self.shown.update(|shown| {
            shown.push(Toast { id, error, text });
            if shown.len() > MAX_SHOWN {
                shown.remove(0);
            }
        });
        self.owner.run(|| {
            spawn(async move {
                timer(if error { ERROR_TIME } else { INFO_TIME }).await;
                self.dismiss(id);
            })
        });
    }

    pub fn dismiss(self, id: u64) {
        self.shown
            .update(|shown| shown.retain(|toast| toast.id != id));
    }
}
