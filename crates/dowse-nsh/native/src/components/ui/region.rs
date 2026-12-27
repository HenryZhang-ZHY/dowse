//! A part of a view that is drawn again when its data changes.

use nsh_core::prelude::*;

/// Draw what `read` gives, again whenever it gives something else. Entities
/// notify often and about anything, so only a difference redraws; what a
/// control in the region holds (focus, an open menu) goes when it does.
pub fn region<T, E>(read: impl Fn() -> T + 'static, draw: impl Fn(T) -> E + 'static) -> AnyElement
where
    T: Clone + PartialEq + 'static,
    E: IntoElements,
{
    let data = computed(read);
    dynamic(move || {
        let data = data.get();
        untracked(|| draw(data))
    })
}
