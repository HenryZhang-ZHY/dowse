//! The windows to show, as data. The pages draw one window for each frame
//! and follow what the state asks of it, so the state holds no handle of a
//! window and says nothing about how one looks.

use nsh_core::prelude::{Signal, signal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameId {
    /// The search window of this id.
    Search(usize),
    DevTools,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub id: FrameId,
    /// How many windows were open before it, which it goes beside.
    pub slot: usize,
    /// Counts the requests to bring it to the front.
    pub focus: u32,
}

/// The app's frames, in the order they opened.
#[derive(Clone, Copy)]
pub struct Frames(Signal<Vec<Frame>>);

impl Frames {
    pub fn new() -> Self {
        Self(signal(Vec::new()))
    }

    pub fn all(self) -> Vec<Frame> {
        self.0.get()
    }

    pub fn open(self, id: FrameId, slot: usize) {
        self.0
            .update(|frames| frames.push(Frame { id, slot, focus: 0 }));
    }

    pub fn close(self, id: FrameId) {
        self.0
            .update(|frames| frames.retain(|frame| frame.id != id));
    }

    pub fn focus(self, id: FrameId) {
        self.0.update(|frames| {
            if let Some(frame) = frames.iter_mut().find(|frame| frame.id == id) {
                frame.focus += 1;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::bench::Bench;

    #[test]
    fn a_frame_is_asked_for_the_front_until_it_closes() {
        Bench::start().act(|_| {
            let frames = Frames::new();
            frames.open(FrameId::Search(1), 0);
            frames.open(FrameId::DevTools, 1);
            frames.focus(FrameId::Search(1));
            frames.close(FrameId::DevTools);
            frames.focus(FrameId::DevTools);
            assert_eq!(
                frames.all(),
                [Frame {
                    id: FrameId::Search(1),
                    slot: 0,
                    focus: 1
                }]
            );
        });
    }
}
