//! The log's records in the developer tools.

use std::cell::Cell;

use nsh_core::prelude::*;

use super::ui::*;
use crate::entity::look;
use crate::state::devtools::{self, DevTools};
use dowse_core::diagnostics::log::{LogEntry, LogLevel, format_time};

/// The log's records as they are written, the newest last.
#[component]
pub fn LogRecords() -> impl IntoElement {
    let Some(tools) = look(devtools::current) else {
        return view();
    };
    let tools = stored(tools);
    let area = element_ref();
    let shown = Cell::new(0);
    effect(move || {
        let (follow, count) = tools.get().get(|tools| (tools.follow, tools.shown_count()));
        if follow && shown.replace(count) != count {
            nsh_core::element::after_render(move || area.scroll_to_end(false));
        }
    });
    view()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            list(
                move || tools.get().get(DevTools::shown_count),
                move |at| {
                    region(
                        move || {
                            tools.get().get(|tools| {
                                let index = at.index();
                                let entry = tools.shown_entry(index)?.clone();
                                Some((index, entry))
                            })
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
