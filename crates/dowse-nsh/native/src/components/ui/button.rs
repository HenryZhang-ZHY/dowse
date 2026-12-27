//! Buttons: of an icon, of an icon and words, and words that act as a link.
//! They match the pages' small ghost buttons (`app/ui/button.tsx`).

use nsh_base::{ButtonElement, TooltipElement, button, tooltip};
use nsh_core::prelude::*;

use super::{Icon, icon, theme};

const HEIGHT: Points = Points(24.);
const ICON_SIZE: f32 = 14.;

/// What a control does, shown while the pointer rests on it.
pub fn tip(text_: impl IntoReactive<SharedString>) -> TooltipElement {
    tooltip()
        .placement(Placement::Bottom)
        .rounded(theme::RADIUS)
        .bg(theme::popover())
        .border_1()
        .border_color(theme::border())
        .shadow_md()
        .px_2()
        .py_1()
        .max_w(px(420.))
        .child(text(text_).text_xs().text_color(theme::foreground()))
}

/// The shape both buttons share, and how it answers the pointer and the
/// keyboard: its surface shows only under the pointer.
fn ghost(on_press: impl Fn() + 'static) -> ButtonElement {
    button()
        .flex_row()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(HEIGHT)
        .rounded(theme::RADIUS)
        .hover(|s| s.bg(theme::accent()))
        .active(|s| s.opacity(0.7))
        .focus_visible(|s| s.outline(px(2.)).outline_color(theme::ring()))
        .disabled_style(|s| s.opacity(0.4))
        .on_press(on_press)
}

/// A button showing only an icon; `label` says what it does.
pub fn icon_button(
    glyph: Icon,
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let label = label.into_reactive();
    ghost(on_press)
        .w(HEIGHT)
        .accessibility_label(label.clone().map(Some))
        .child(icon(glyph, ICON_SIZE).tint_color(theme::foreground()))
        .tooltip(tip(label))
}

/// A button with words, and an icon before them when there is one.
pub fn text_button(
    glyph: Option<Icon>,
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    ghost(on_press)
        .px(px(8.))
        .children(glyph.map(|glyph| icon(glyph, ICON_SIZE).tint_color(theme::foreground())))
        .child(
            text(label)
                .number_of_lines(1)
                .font_weight(FontWeight::MEDIUM)
                .text_xs()
                .text_color(theme::foreground()),
        )
}

/// Words that do something, underlined under the pointer.
pub fn link_button(
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .flex_none()
        .rounded(px(3.))
        .on_press(on_press)
        .focus_visible(|s| s.outline(px(2.)).outline_color(theme::ring()))
        .group()
        .child(
            text(label)
                .number_of_lines(1)
                .text_color(theme::link())
                .group_hover(|s| s.underline()),
        )
}
