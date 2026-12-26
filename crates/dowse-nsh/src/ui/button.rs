//! Buttons: of an icon, of an icon and words, and words that act as a link.

use nsh_base::{ButtonElement, TooltipElement, button, tooltip};
use nsh_core::prelude::*;

use super::{Icon, icon, theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Shows its surface only under the pointer.
    Ghost,
    Outline,
    /// The one thing to do here.
    Primary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Small,
    Medium,
}

impl Scale {
    fn height(self) -> f32 {
        match self {
            Scale::Small => 24.,
            Scale::Medium => 30.,
        }
    }

    pub fn icon(self) -> f32 {
        match self {
            Scale::Small => 14.,
            Scale::Medium => 16.,
        }
    }
}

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

/// The shape every button shares.
fn shape<B: Styled>(button: B, kind: Kind, size: Scale) -> B {
    let button = button
        .flex_row()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(size.height()))
        .rounded(theme::RADIUS);
    match kind {
        Kind::Ghost => button,
        Kind::Outline => button
            .border_1()
            .border_color(theme::input())
            .bg(theme::background()),
        Kind::Primary => button.bg(theme::primary()),
    }
}

/// How a button answers the pointer and the keyboard.
fn states(button: ButtonElement, kind: Kind) -> ButtonElement {
    button
        .hover(move |s| match kind {
            Kind::Primary => s.opacity(0.88),
            _ => s.bg(theme::accent()),
        })
        .active(|s| s.opacity(0.7))
        .focus_visible(|s| s.outline(px(2.)).outline_color(theme::ring()))
        .disabled_style(|s| s.opacity(0.4))
}

fn ink(kind: Kind) -> AdaptiveColor {
    match kind {
        Kind::Primary => theme::primary_foreground(),
        _ => theme::foreground(),
    }
}

/// A button showing only an icon; `label` says what it does.
pub fn icon_button(
    glyph: Icon,
    size: Scale,
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let label = label.into_reactive();
    let button = shape(button(), Kind::Ghost, size).w(px(size.height()));
    states(button, Kind::Ghost)
        .accessibility_label(label.clone().map(Some))
        .on_press(on_press)
        .child(icon(glyph, size.icon()).tint_color(theme::foreground()))
        .tooltip(tip(label))
}

/// An icon button that stays pressed while `on`.
pub fn toggle_button(
    glyph: Icon,
    size: Scale,
    label: impl IntoReactive<SharedString>,
    on: impl Fn() -> bool + Clone + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let label = label.into_reactive();
    let (shown, tinted) = (on.clone(), on.clone());
    let button = shape(button(), Kind::Ghost, size).w(px(size.height()));
    states(button, Kind::Ghost)
        .accessibility_label(label.clone().map(Some))
        .selected(on)
        .style_when(shown, |s| s.bg(theme::primary()))
        .on_press(on_press)
        .child(icon(glyph, size.icon()).tint_color(move || {
            if tinted() {
                theme::primary_foreground()
            } else {
                theme::foreground()
            }
        }))
        .tooltip(tip(label))
}

/// A button with words, and an icon before them when there is one.
pub fn text_button(
    kind: Kind,
    size: Scale,
    glyph: Option<Icon>,
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let button = shape(button(), kind, size).px(px(match size {
        Scale::Small => 8.,
        Scale::Medium => 12.,
    }));
    states(button, kind)
        .on_press(on_press)
        .children(glyph.map(|glyph| icon(glyph, size.icon()).tint_color(ink(kind))))
        .child(words(size, label).text_color(ink(kind)))
}

fn words(size: Scale, label: impl IntoReactive<SharedString>) -> Text {
    let label = text(label)
        .number_of_lines(1)
        .font_weight(FontWeight::MEDIUM);
    match size {
        Scale::Small => label.text_xs(),
        Scale::Medium => label.text_sm(),
    }
}

/// What opens a menu: a button in looks. The menu itself answers the press.
pub fn menu_trigger(
    kind: Kind,
    size: Scale,
    glyph: Option<Icon>,
    label: Option<Reactive<SharedString>>,
    caret: bool,
) -> View {
    let wide = label.is_some();
    let trigger = shape(view(), kind, size)
        .cursor_pointer()
        .hover(move |s| match kind {
            Kind::Primary => s.opacity(0.88),
            _ => s.bg(theme::accent()),
        })
        .active(|s| s.opacity(0.7));
    let trigger = if wide {
        trigger.px(px(match size {
            Scale::Small => 8.,
            Scale::Medium => 12.,
        }))
    } else {
        trigger.w(px(size.height()))
    };
    trigger
        .children(glyph.map(|glyph| icon(glyph, size.icon()).tint_color(ink(kind))))
        .children(label.map(|label| words(size, label).text_color(ink(kind))))
        .children(caret.then(|| icon(Icon::ChevronDown, 12.).tint_color(ink(kind))))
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
