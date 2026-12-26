//! The developer tools window: the log as it is written, the metrics, and
//! the latest searches.

use std::cell::Cell;

use nsh_base::title_bar;
use nsh_core::desktop::WindowPosition;
use nsh_core::element::desktop::{WindowRef, current_window, open_window, window};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use super::commands::Cmd;
use super::scope::section_title;
use super::window::{TITLE_BAR_HEIGHT, attributes, toasts};
use crate::entity::{Context, Entity, act, look};
use crate::state::devtools::{self, DevTools, Page};
use crate::ui::*;
use dowse::cli::output;
use dowse::diagnostics::log::format_time;
use dowse::diagnostics::log::{LogEntry, LogLevel};
use dowse::diagnostics::metrics::{MetricsSnapshot, SearchRecord, TimingSummary};

const SIZE: (f32, f32) = (1100., 720.);
const MIN_SIZE: (f32, f32) = (640., 400.);

#[derive(Clone, Copy)]
struct Tools(Stored<Entity<DevTools>>);

impl Tools {
    fn get<R>(self, f: impl FnOnce(&DevTools) -> R) -> R {
        self.0.get().get(f)
    }

    fn act<R>(self, f: impl FnOnce(&mut DevTools, &mut Context<DevTools>) -> R) -> R {
        self.0.get().act(f)
    }
}

pub fn open(tools: &Entity<DevTools>) -> Option<WindowRef> {
    let tools = tools.clone();
    open_window(
        window()
            .id("devtools")
            .title("Developer Tools — dowse")
            .default_size(size(px(SIZE.0), px(SIZE.1)))
            .default_position(WindowPosition::Center)
            .attributes(attributes(MIN_SIZE))
            .on_open_change(|change| {
                if !change.open {
                    act(devtools::closed);
                }
            })
            .content(move || content(tools.clone())),
    )
}

fn content(tools: Entity<DevTools>) -> impl IntoElement {
    let messages = tools.get(|tools| tools.toasts.clone());
    let tools = Tools(stored(tools));
    let this = current_window();
    for keys in Cmd::DevTools.keys() {
        let this = this.clone();
        let options = KeyOptions {
            when: When::Always,
            ..Default::default()
        };
        on_key_with(keys, options, move |_| this.close());
    }
    view()
        .relative()
        .size_full()
        .bg(theme::background())
        .text_color(theme::foreground())
        .child(header(tools))
        .child(region(
            move || tools.get(|tools| tools.page),
            move |page| match page {
                Page::Logs => logs(tools).into_element(),
                Page::Metrics => metrics(tools).into_element(),
                Page::Searches => searches(tools).into_element(),
            },
        ))
        .child(toasts(messages))
}

fn header(tools: Tools) -> impl IntoElement {
    let pages = Page::ALL
        .map(|page| (page, None, Reactive::Static(page.label().into())))
        .to_vec();
    title_bar()
        .h(TITLE_BAR_HEIGHT)
        .flex_none()
        .bg(theme::sidebar())
        .border_b_1()
        .border_color(theme::border())
        .child(
            row()
                .flex_1()
                .h_full()
                .gap_2()
                .px_3()
                .child(segmented(
                    pages,
                    move || tools.get(|tools| tools.page),
                    move |page| tools.act(|tools, cx| tools.show_page(page, cx)),
                ))
                .child(view().flex_1())
                .child(
                    text_button(
                        Kind::Ghost,
                        Scale::Small,
                        Some(Icon::ClipboardCopy),
                        "Copy Diagnostics",
                        move || tools.act(|tools, cx| tools.copy_diagnostics(cx)),
                    )
                    .tooltip(tip("Copy the status, metrics and latest log records")),
                )
                .child(
                    text_button(
                        Kind::Ghost,
                        Scale::Small,
                        Some(Icon::FolderOpen),
                        "Log File",
                        move || look(|cx| tools.get(|tools| tools.show_log_file(cx))),
                    )
                    .tooltip(tip("Show the log file in the file manager")),
                ),
        )
}

// ----- logs --------------------------------------------------------------------

const LEVELS: [LogLevel; 5] = [
    LogLevel::Error,
    LogLevel::Warn,
    LogLevel::Info,
    LogLevel::Debug,
    LogLevel::Trace,
];

fn logs(tools: Tools) -> impl IntoElement {
    let filter = tools.get(|tools| tools.filter.clone());
    let levels = LEVELS
        .map(|level| {
            let label = capitalized(level.name());
            (level, None, Reactive::Static(label.into()))
        })
        .to_vec();
    let toolbar = row()
        .flex_none()
        .gap_3()
        .px_3()
        .py_2()
        .child(segmented(
            levels,
            move || tools.get(|tools| tools.level),
            move |level| tools.act(|tools, cx| tools.set_level(level, cx)),
        ))
        .child(
            view().w(px(280.)).child(
                field(&filter, "Filter by text or module")
                    .icon(Icon::Search)
                    .clearable()
                    .on_change(move || tools.act(|tools, cx| tools.refilter(cx))),
            ),
        )
        .child(tick_box(
            "Follow",
            Some("Follow"),
            move || {
                if tools.get(|tools| tools.follow) {
                    Tick::On
                } else {
                    Tick::Off
                }
            },
            Reactive::Static(false),
            move || tools.act(|tools, cx| tools.set_follow(!tools.follow, cx)),
        ))
        .child(view().flex_1())
        .child(
            note(move || {
                tools.get(|tools| {
                    format!(
                        "{} of {} records",
                        output::number(tools.shown_count()),
                        output::number(tools.entry_count())
                    )
                })
            })
            .tabular_nums(),
        );
    view()
        .flex_1()
        .min_h_0()
        .child(toolbar)
        .child(records(tools))
}

fn records(tools: Tools) -> impl IntoElement {
    let area = element_ref();
    let shown = Cell::new(0);
    effect(move || {
        let (follow, count) = tools.get(|tools| (tools.follow, tools.shown_count()));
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
                move || tools.get(DevTools::shown_count),
                move |at| {
                    region(
                        move || {
                            tools.get(|tools| {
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

// ----- metrics -----------------------------------------------------------------

fn tile(title: &'static str, value: String, detail: String) -> impl IntoElement {
    view()
        .w(px(250.))
        .gap_1()
        .p_3()
        .rounded(theme::RADIUS_LARGE)
        .border_1()
        .border_color(theme::border())
        .child(note(title))
        .child(
            text(value)
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .tabular_nums(),
        )
        .child(note(detail).tabular_nums())
}

fn timing(timing: &TimingSummary) -> String {
    if timing.count == 0 {
        return "none yet".into();
    }
    format!(
        "p50 {} · p95 {} · max {}",
        output::ms(timing.p50_ms),
        output::ms(timing.p95_ms),
        output::ms(timing.max_ms)
    )
}

fn metrics(tools: Tools) -> impl IntoElement {
    scrolling(
        view()
            .p_4()
            .gap_4()
            .child(dynamic(move || {
                tiles(&tools.get(|tools| tools.snapshot.clone()))
            }))
            .child(section_title("Command-line requests".into()))
            .child(
                text(move || {
                    let requests: Vec<String> = tools.get(|tools| {
                        let requests = tools.snapshot.requests.iter();
                        requests
                            .map(|(kind, count)| format!("{kind}: {count}"))
                            .collect()
                    });
                    if requests.is_empty() {
                        "none yet".to_string()
                    } else {
                        requests.join(" · ")
                    }
                })
                .text_sm(),
            )
            .child(section_title("Open repositories".into()))
            .child(region(
                move || {
                    tools.get(|tools| {
                        let repos = tools.repos.iter();
                        repos
                            .map(|repo| (repo.info.name.clone(), repo.index_summary()))
                            .collect::<Vec<_>>()
                    })
                },
                |repos| {
                    if repos.is_empty() {
                        return vec![
                            text("none")
                                .text_sm()
                                .text_color(theme::muted())
                                .into_element(),
                        ];
                    }
                    repos
                        .into_iter()
                        .map(|(name, summary)| {
                            row()
                                .gap_3()
                                .min_h(px(32.))
                                .border_b_1()
                                .border_color(theme::border())
                                .child(
                                    line(name)
                                        .w(px(200.))
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(line(summary).flex_1().text_sm().text_color(theme::muted()))
                                .into_element()
                        })
                        .collect()
                },
            )),
    )
}

fn tiles(snapshot: &MetricsSnapshot) -> impl IntoElement + use<> {
    let count = |timing: &TimingSummary| output::number(timing.count as usize);
    let [errors, warnings, ..] = snapshot.log_counts;
    let builds = timing(&snapshot.index_builds);
    view()
        .flex_row()
        .flex_wrap()
        .gap_3()
        .child(tile(
            "Memory",
            snapshot.memory_bytes.map_or_else(
                || "unknown".into(),
                |bytes| format!("{:.0} MB", bytes as f64 / 1_048_576.0),
            ),
            format!("up {}", uptime(snapshot.uptime_ms)),
        ))
        .child(tile(
            "Searches from windows",
            count(&snapshot.window_searches),
            timing(&snapshot.window_searches),
        ))
        .child(tile(
            "Searches from the command line",
            count(&snapshot.cli_searches),
            timing(&snapshot.cli_searches),
        ))
        .child(tile(
            "File reads the indexes spared",
            format!("{:.1}%", snapshot.index_savings * 100.0),
            "of the files in scope, over every search".into(),
        ))
        .child(tile(
            "Index loads",
            count(&snapshot.index_loads),
            timing(&snapshot.index_loads),
        ))
        .child(tile(
            "Index builds",
            count(&snapshot.index_builds),
            match snapshot.index_build_failures {
                0 => builds,
                failures => format!("{failures} failed · {builds}"),
            },
        ))
        .child(tile(
            "Index updates",
            count(&snapshot.index_updates),
            timing(&snapshot.index_updates),
        ))
        .child(tile(
            "Log problems",
            format!("{errors} errors"),
            format!("{warnings} warnings among the records kept"),
        ))
}

// ----- searches ----------------------------------------------------------------

/// The columns and their widths; the last takes what is left.
const COLUMNS: [(&str, Option<f32>); 8] = [
    ("Time", Some(70.)),
    ("From", Some(60.)),
    ("Took", Some(72.)),
    ("Choosing", Some(72.)),
    ("Read", Some(120.)),
    ("Found", Some(160.)),
    ("Bytes", Some(80.)),
    ("Query", None),
];

fn sized(cell: Text, width: Option<f32>) -> Text {
    match width {
        Some(width) => cell.w(px(width)).flex_none(),
        None => cell.flex_1(),
    }
}

fn searches(tools: Tools) -> impl IntoElement {
    let header = row()
        .flex_none()
        .gap_3()
        .px_3()
        .py_1()
        .border_b_1()
        .border_color(theme::border())
        .children(
            COLUMNS
                .map(|(name, width)| sized(note(name), width))
                .to_vec(),
        );
    view().flex_1().min_h_0().child(header).child(scrolling(
        view().child(region(
            move || tools.get(|tools| tools.snapshot.recent_searches.clone()),
            |searches| {
                if searches.is_empty() {
                    return vec![
                        text("No searches yet. Searches from windows and from the command line show here, newest first.")
                            .p_4()
                            .text_sm()
                            .text_color(theme::muted())
                            .into_element(),
                    ];
                }
                searches
                    .iter()
                    .enumerate()
                    .map(|(index, search)| search_row(index, search).into_element())
                    .collect()
            },
        )),
    ))
}

fn search_row(index: usize, search: &SearchRecord) -> impl IntoElement + use<> {
    let values = [
        format_time(search.time_ms)[11..19].to_string(),
        search.origin.name().to_string(),
        output::ms(search.elapsed_ms),
        output::ms(search.candidates_ms),
        format!(
            "{} / {}",
            output::number(search.searched_files),
            output::number(search.corpus_files)
        ),
        format!(
            "{} lines, {} files{}",
            output::number(search.matched_lines),
            output::number(search.files),
            if search.truncated { " (cut)" } else { "" }
        ),
        format!("{:.0} KB", search.bytes_read as f64 / 1024.0),
        search.query.clone(),
    ];
    let cells: Vec<Text> = values
        .into_iter()
        .zip(COLUMNS)
        .map(|(value, (_, width))| sized(line(value).text_sm().tabular_nums(), width))
        .collect();
    let row = row().gap_3().px_3().py_1().children(cells);
    if index % 2 == 1 {
        row.bg(theme::secondary())
    } else {
        row
    }
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn uptime(ms: u64) -> String {
    let minutes = ms / 60_000;
    match minutes {
        0 => format!("{}s", ms / 1000),
        1..60 => format!("{minutes}m"),
        _ => format!("{}h {}m", minutes / 60, minutes % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_reads_in_its_largest_units() {
        assert_eq!(uptime(59_000), "59s");
        assert_eq!(uptime(60_000), "1m");
        assert_eq!(uptime(3_600_000), "1h 0m");
        assert_eq!(uptime(5_460_000), "1h 31m");
    }
}
