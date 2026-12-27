//! Short messages shown over a window for a few seconds.

use std::time::Duration;

use crate::entity::*;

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

#[derive(Default)]
pub struct Toasts {
    next_id: u64,
    shown: Vec<Toast>,
}

impl Toasts {
    /// The messages shown, oldest first.
    pub fn shown(&self) -> &[Toast] {
        &self.shown
    }

    pub fn push(&mut self, text: String, error: bool, cx: &mut Context<Self>) {
        self.next_id += 1;
        let id = self.next_id;
        self.shown.push(Toast { id, error, text });
        if self.shown.len() > MAX_SHOWN {
            self.shown.remove(0);
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.timer(if error { ERROR_TIME } else { INFO_TIME }).await;
            this.update(cx, |this, cx| this.dismiss(id, cx)).ok();
        })
        .detach();
    }

    pub fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        self.shown.retain(|toast| toast.id != id);
        cx.notify();
    }
}
