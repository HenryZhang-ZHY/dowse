//! The icons, for the pages.

use nsh_core::prelude::*;

use super::ui;

/// The props of [`Icon`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct IconProps {
    /// Which one.
    pub name: Prop<ui::Icon>,
    /// Its width and height in points (16 when left out).
    #[prop(default = 16.)]
    pub size: Prop<f32>,
}

/// One of the app's icons, in the colour of a `tint-*` class. It is
/// decoration: what it stands on says what it means.
#[component]
pub fn Icon(props: IconProps) -> impl IntoElement {
    ui::live_icon(move || props.name.get(), props.size.get_untracked())
}
