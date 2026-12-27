//! Work that outlasts the call that asked for it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nsh_core::prelude::{Owner, Spawned, Stored, batch, blocking, spawn, stored, untracked};

/// Change the state from a view's handler or a task: bindings follow once
/// all of it is done, and none that happens to run `f` follows what it reads.
pub fn act<R>(f: impl FnOnce() -> R) -> R {
    batch(|| untracked(f))
}

/// Run `work`, which blocks, on another thread. It goes on when nobody waits
/// for it any more.
pub async fn background<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
    blocking(work)
        .await
        .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
}

/// Room for one task: starting another ends the one there, and so does the
/// end of the owner this was made under.
#[derive(Clone, Copy)]
pub struct Slot {
    owner: Owner,
    task: Stored<Option<Spawned<()>>>,
}

impl Slot {
    pub fn new() -> Self {
        Self {
            owner: Owner::current(),
            task: stored(None),
        }
    }

    pub fn start(self, task: impl Future<Output = ()> + 'static) {
        self.stop();
        let task = self.owner.run(|| spawn(task));
        self.task.replace(Some(task));
    }

    pub fn stop(self) {
        if let Some(task) = self.task.replace(None) {
            task.cancel();
        }
    }

    /// Whether a task was started and not stopped; it may have finished.
    pub fn is_taken(self) -> bool {
        self.task.with(|task| task.is_some())
    }
}

/// Tells work on another thread to stop once this is gone, as when the task
/// waiting for it ends.
#[derive(Default)]
pub struct StopOnDrop(Arc<AtomicBool>);

impl StopOnDrop {
    pub fn flag(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }
}

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Run `task` to its end, whatever asked for it.
pub fn spawn_detached(task: impl Future<Output = ()> + 'static) {
    Owner::detached().run(|| spawn(task));
}

/// Let go of what was made under `owner`, once the views that show it are
/// gone.
pub fn dispose_after_views(owner: Owner) {
    nsh_core::element::after_render(move || owner.dispose());
}
