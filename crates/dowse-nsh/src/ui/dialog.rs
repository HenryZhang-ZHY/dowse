//! Dialogs over a window.

use nsh_base::dialog;
use nsh_core::prelude::*;

use super::theme;

/// A card over a darkened window, `width` points wide and `top` points from
/// the top or, without it, in the middle. Escape and a press outside close
/// it.
pub fn modal(
    label: &'static str,
    width: f32,
    top: Option<f32>,
    close: impl Fn() + Clone + 'static,
    content: impl IntoElement,
) -> impl IntoElement {
    let card = view()
        .w(px(width))
        .max_w(relative(0.94))
        .max_h(relative(0.9))
        .rounded(px(12.))
        .border_1()
        .border_color(theme::border())
        .bg(theme::popover())
        .shadow_xl()
        .child(content);
    let card = match top {
        Some(top) => card.mx(auto()).mt(px(top)),
        None => card.m(auto()),
    };
    dialog()
        .label(label)
        .on_cancel(close.clone())
        .flex_1()
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(theme::backdrop())
                .on_press(close),
        )
        .child(card)
}
