//! Colours by what they are for. Each follows the light or dark appearance
//! by itself, so reading one is not a binding.

use nsh_base::theme as base;
use nsh_core::prelude::*;

pub fn background() -> AdaptiveColor {
    base().background
}

pub fn foreground() -> AdaptiveColor {
    base().foreground
}

/// Text that explains, and icons.
pub fn muted() -> AdaptiveColor {
    base().muted_foreground
}

/// The surface of headers and of panels set apart from the page.
pub fn secondary() -> AdaptiveColor {
    base().secondary
}

/// What is chosen, or under the pointer.
pub fn accent() -> AdaptiveColor {
    base().accent
}

pub fn accent_foreground() -> AdaptiveColor {
    base().accent_foreground
}

pub fn primary() -> AdaptiveColor {
    base().primary
}

pub fn primary_foreground() -> AdaptiveColor {
    base().primary_foreground
}

pub fn popover() -> AdaptiveColor {
    base().popover
}

pub fn sidebar() -> AdaptiveColor {
    base().sidebar
}

pub fn border() -> AdaptiveColor {
    base().border
}

/// The outline of a control.
pub fn input() -> AdaptiveColor {
    base().input
}

/// Around what has the keyboard.
pub fn ring() -> AdaptiveColor {
    base().ring
}

pub fn danger() -> AdaptiveColor {
    base().destructive
}

pub fn warning() -> AdaptiveColor {
    AdaptiveColor::new(rgb(0xb45309), rgb(0xfbbf24))
}

pub fn success() -> AdaptiveColor {
    AdaptiveColor::new(rgb(0x15803d), rgb(0x4ade80))
}

pub fn info() -> AdaptiveColor {
    AdaptiveColor::new(rgb(0x1d4ed8), rgb(0x60a5fa))
}

pub fn link() -> AdaptiveColor {
    info()
}

/// Behind the text a search matched.
pub fn matched() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0xfacc158c), rgba(0xfacc1566))
}

/// Behind the line shown in the preview.
pub fn previewed() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0xfacc152e), rgba(0xfacc1529))
}

/// Behind a dialog.
pub fn backdrop() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0x00000059), rgba(0x00000099))
}

pub const RADIUS: Points = Points(6.0);
pub const RADIUS_LARGE: Points = Points(10.0);

/// The font of code, paths and logs: the first of these the machine has.
pub const MONO: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(target_os = "windows") {
    "Consolas"
} else {
    "monospace"
};
pub const MONO_SIZE: Points = Points(13.0);
