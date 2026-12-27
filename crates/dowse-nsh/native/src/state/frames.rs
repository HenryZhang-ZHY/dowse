//! The windows to show, as data. The pages draw one window for each frame
//! and follow what the state asks of it, so the state holds no handle of a
//! window and says nothing about how one looks.

use crate::entity::*;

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
pub struct Frames(Vec<Frame>);

struct Shared(Entity<Frames>);

impl Frames {
    pub fn init(cx: &mut App) {
        let frames = cx.new(|_| Self(Vec::new()));
        cx.set_global(Shared(frames));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global(|shared: &Shared| shared.0.clone())
    }

    pub fn all(&self) -> &[Frame] {
        &self.0
    }

    fn change(cx: &mut App, f: impl FnOnce(&mut Vec<Frame>)) {
        Self::global(cx).update(cx, |frames, cx| {
            f(&mut frames.0);
            cx.notify();
        });
    }

    pub fn open(id: FrameId, slot: usize, cx: &mut App) {
        Self::change(cx, |frames| frames.push(Frame { id, slot, focus: 0 }));
    }

    pub fn close(id: FrameId, cx: &mut App) {
        Self::change(cx, |frames| frames.retain(|frame| frame.id != id));
    }

    pub fn focus(id: FrameId, cx: &mut App) {
        Self::change(cx, |frames| {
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
        Bench::start().act(|_, cx| {
            Frames::open(FrameId::Search(1), 0, cx);
            Frames::open(FrameId::DevTools, 1, cx);
            Frames::focus(FrameId::Search(1), cx);
            Frames::close(FrameId::DevTools, cx);
            Frames::focus(FrameId::DevTools, cx);
            let frames = Frames::global(cx).read(cx).all().to_vec();
            assert_eq!(
                frames,
                [Frame {
                    id: FrameId::Search(1),
                    slot: 0,
                    focus: 1
                }]
            );
        });
    }
}
