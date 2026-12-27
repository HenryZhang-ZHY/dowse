//! Small things that say something: chips, notes, progress and checkboxes.

use nsh_base::{checkbox, progress};
use nsh_core::prelude::*;

use super::{Icon, icon, theme};

pub fn row() -> View {
    view().flex_row().items_center()
}

/// Words, in the size of explanations.
pub fn note(words: impl IntoReactive<SharedString>) -> Text {
    text(words).text_xs().text_color(theme::muted())
}

/// Words on one line, cut short where there is no room.
pub fn line(words: impl IntoReactive<SharedString>) -> Text {
    text(words).number_of_lines(1).min_w_0()
}

/// A small rounded label.
pub fn chip(
    glyph: Option<Icon>,
    words: impl IntoReactive<SharedString>,
    color: Option<AdaptiveColor>,
) -> View {
    let color = color.unwrap_or_else(theme::muted);
    row()
        .flex_none()
        .gap_1()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .children(glyph.map(|glyph| icon(glyph, 12.).tint_color(color)))
        .child(text(words).number_of_lines(1).text_xs().text_color(color))
}

/// A bar filled to `value` of 1, or moving when that is unknown.
pub fn meter(
    label: &'static str,
    value: impl Fn() -> Option<f32> + Clone + 'static,
) -> impl IntoElement {
    let known = value.clone();
    progress()
        .accessibility_label(label)
        .value(move || value().unwrap_or(0.) * 100.)
        .track_style(|s| {
            s.h(px(6.))
                .rounded_full()
                .overflow_hidden()
                .bg(theme::accent())
        })
        .indicator_style(|s| s.h_full().rounded_full().bg(theme::primary()))
        .indeterminate(move || known().is_none())
}

/// How far a box is ticked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum Tick {
    #[default]
    Off,
    On,
    /// Some of what the box stands for is on.
    Some,
}

/// A checkbox; `words` beside it are part of what can be pressed.
pub fn tick_box(
    label: impl IntoReactive<SharedString>,
    words: Option<&'static str>,
    state: impl Fn() -> Tick + Clone + 'static,
    disabled: Reactive<bool>,
    on_change: impl Fn() + 'static,
) -> impl IntoElement {
    let (marked, dash) = (state.clone(), state.clone());
    checkbox()
        .accessibility_label(label.into_reactive().map(Some))
        .checked(move || state() != Tick::Off)
        .disabled(disabled)
        .on_change(move |_: &bool| on_change())
        .flex_row()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .disabled_style(|s| s.opacity(0.5))
        .focus_visible(|s| s.outline(px(2.)).outline_color(theme::ring()))
        .indicator_style(|s| {
            s.size(px(16.))
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(theme::muted())
                .checked(|s| s.bg(theme::primary()).border_color(theme::primary()))
        })
        .indicator(when(
            move || marked() != Tick::Off,
            move || {
                let dash = dash.clone();
                super::live_icon(
                    move || {
                        if dash() == Tick::Some {
                            Icon::Minus
                        } else {
                            Icon::Check
                        }
                    },
                    12.,
                )
                .tint_color(theme::primary_foreground())
            },
        ))
        .children(words.map(|words| text(words).text_sm()))
}
