//! The log's records in the developer tools.

use nsh_core::prelude::*;

use super::ui::*;
use crate::state::devtools;
use dowse_core::diagnostics::log::{LogEntry, LogLevel, format_time};

/// The log's records as they are written, the newest last.
#[component]
pub fn LogRecords() -> impl IntoElement {
    let Some(tools) = devtools().current() else {
        return view();
    };
    let area = element_ref();
    let shown = computed(move || tools.shown_count());
    effect(move || {
        shown.get();
        if tools.follow.get() {
            nsh_core::element::after_render(move || area.scroll_to_end(false));
        }
    });
    view()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            list(
                move || shown.get(),
                move |at| {
                    region(
                        move || {
                            let index = at.index();
                            Some((index, tools.shown_entry(index)?))
                        },
                        |entry| entry.map(|(index, entry)| record(index, entry)),
                    )
                },
            )
            .estimated_item_size(px(20.))
            .element_ref(&area)
            .scrollbar(false)
            .flex_1(),
        )
        .child(bar(area))
}

fn record(index: usize, entry: LogEntry) -> impl IntoElement {
    let color = match entry.level {
        LogLevel::Error => theme::danger(),
        LogLevel::Warn => theme::warning(),
        LogLevel::Info => theme::info(),
        LogLevel::Debug | LogLevel::Trace => theme::muted(),
    };
    let mono = |words: String| {
        text(words)
            .flex_none()
            .font_family(theme::MONO)
            .text_size(theme::MONO_SIZE)
    };
    let row = view().flex_row().items_start().px_3().py(px(1.)).gap_3();
    let row = if index % 2 == 1 {
        row.bg(theme::secondary())
    } else {
        row
    };
    row.child(mono(format_time(entry.time_ms)[11..23].to_string()).text_color(theme::muted()))
        .child(
            mono(entry.level.name().to_uppercase())
                .w(px(48.))
                .text_color(color),
        )
        .child(mono(entry.target).text_color(theme::muted()))
        .child(mono(entry.message).flex_1().min_w_0().selectable(true))
}
