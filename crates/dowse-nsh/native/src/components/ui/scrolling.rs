//! Scrolling areas with a bar that shows where they are.

use nsh_base::scrollbar;
use nsh_core::prelude::*;

use super::theme;

/// The bar along the right of the scrolling area or list `area`, in a view
/// that holds both and is positioned.
pub fn bar(area: ElementRef) -> impl IntoElement {
    scrollbar()
        .scroll(area)
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(12.))
        .items_end()
        .p(px(2.))
        .thumb_style(|s| {
            s.w(px(6.))
                .rounded_full()
                .bg(theme::muted())
                .opacity(0.45)
                .group_hover(|s| s.w(px(8.)).opacity(0.8))
        })
}
