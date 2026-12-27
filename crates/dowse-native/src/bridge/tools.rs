//! The developer tools window, but for the log records.

use nsh_core::prelude::*;

use crate::state::devtools;
use crate::state::devtools::{DevTools, Metrics, Page};
use crate::state::work::act;
use dowse_core::cli::output;
use dowse_core::diagnostics::log::{LogLevel, format_time};
use dowse_core::diagnostics::metrics::{MetricsSnapshot, SearchRecord, TimingSummary};

/// The developer tools window.
#[module]
pub struct Tools;

/// The window's toolbars.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct ToolsLook {
    pub page: Page,
    /// The least severe level shown.
    pub level: String,
    /// The newest record stays in view.
    pub follow: bool,
    /// `20 of 300 records`.
    pub records: String,
}

/// A number that says how the app does.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct Tile {
    pub title: String,
    pub value: String,
    pub detail: String,
}

/// A repository some window has open.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct OpenRepository {
    pub name: String,
    pub index: String,
}

/// How the app does.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct MetricsLook {
    pub tiles: Vec<Tile>,
    /// What the command line asked for, or that it did not.
    pub requests: String,
    pub repositories: Vec<OpenRepository>,
}

/// One of the latest searches.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct SearchLook {
    pub time: String,
    pub from: String,
    pub took: String,
    pub choosing: String,
    pub read: String,
    pub found: String,
    pub bytes: String,
    pub query: String,
}

#[module]
impl Tools {
    /// The window's toolbars.
    pub fn look(_cx: &mut ModuleCx) -> Memo<ToolsLook> {
        view(|tools| ToolsLook {
            page: tools.page.get(),
            level: tools.level.get().name().into(),
            follow: tools.follow.get(),
            records: format!(
                "{} of {} records",
                output::number(tools.shown_count()),
                output::number(tools.entry_count())
            ),
        })
    }

    /// How the app does.
    pub fn metrics(_cx: &mut ModuleCx) -> Memo<MetricsLook> {
        view(|tools| tools.metrics.with(metrics))
    }

    /// The latest searches, newest first.
    pub fn searches(_cx: &mut ModuleCx) -> Memo<Vec<SearchLook>> {
        view(|tools| {
            tools.metrics.with(|metrics| {
                let searches = metrics.snapshot.recent_searches.iter();
                searches.map(search).collect()
            })
        })
    }

    /// The levels a record can have, the most severe first.
    pub fn levels() -> Vec<String> {
        let levels = LogLevel::ALL.iter();
        levels.map(|level| level.name().to_string()).collect()
    }

    /// Shows a page.
    pub fn show_page(page: Page, _cx: &mut ModuleCx) {
        change(|tools| tools.page.set(page));
    }

    /// Hides records less severe than `level`.
    pub fn set_level(level: String, _cx: &mut ModuleCx) {
        let level = LogLevel::ALL.into_iter().find(|one| one.name() == level);
        if let Some(level) = level {
            change(|tools| tools.level.set(level));
        }
    }

    /// Keeps the newest record in view, or no longer.
    pub fn toggle_follow(_cx: &mut ModuleCx) {
        change(|tools| tools.follow.update(|follow| *follow = !*follow));
    }

    /// Copies the status, metrics and latest log records.
    pub fn copy_diagnostics(_cx: &mut ModuleCx) {
        change(|tools| tools.copy_diagnostics());
    }

    /// Shows the log file in the file manager.
    pub fn show_log_file(_cx: &mut ModuleCx) {
        change(|tools| tools.show_log_file());
    }
}

fn view<T: Default + Clone + PartialEq + 'static>(read: fn(DevTools) -> T) -> Memo<T> {
    super::kept(move || devtools().current().map(read).unwrap_or_default())
}

fn change(f: impl FnOnce(DevTools)) {
    act(|| {
        if let Some(tools) = devtools().current() {
            f(tools);
        }
    });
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

fn metrics(metrics: &Metrics) -> MetricsLook {
    let requests = metrics.snapshot.requests.iter();
    let requests: Vec<String> = requests
        .map(|(kind, count)| format!("{kind}: {count}"))
        .collect();
    MetricsLook {
        tiles: tiles(&metrics.snapshot),
        requests: if requests.is_empty() {
            "none yet".into()
        } else {
            requests.join(" · ")
        },
        repositories: metrics
            .repos
            .iter()
            .map(|repo| OpenRepository {
                name: repo.info.name.clone(),
                index: repo.index_summary(),
            })
            .collect(),
    }
}

fn tiles(snapshot: &MetricsSnapshot) -> Vec<Tile> {
    let tile = |title: &str, value: String, detail: String| Tile {
        title: title.into(),
        value,
        detail,
    };
    let timed = |title: &str, summary: &TimingSummary| {
        tile(
            title,
            output::number(summary.count as usize),
            timing(summary),
        )
    };
    let [errors, warnings, ..] = snapshot.log_counts;
    let mut builds = timed("Index builds", &snapshot.index_builds);
    if snapshot.index_build_failures > 0 {
        builds.detail = format!(
            "{} failed · {}",
            snapshot.index_build_failures, builds.detail
        );
    }
    vec![
        tile(
            "Memory",
            snapshot.memory_bytes.map_or_else(
                || "unknown".into(),
                |bytes| format!("{:.0} MB", bytes as f64 / 1_048_576.0),
            ),
            format!("up {}", uptime(snapshot.uptime_ms)),
        ),
        timed("Searches from windows", &snapshot.window_searches),
        timed("Searches from the command line", &snapshot.cli_searches),
        tile(
            "File reads the indexes spared",
            format!("{:.1}%", snapshot.index_savings * 100.0),
            "of the files in scope, over every search".into(),
        ),
        timed("Index loads", &snapshot.index_loads),
        builds,
        timed("Index updates", &snapshot.index_updates),
        tile(
            "Log problems",
            format!("{errors} errors"),
            format!("{warnings} warnings among the records kept"),
        ),
    ]
}

fn search(search: &SearchRecord) -> SearchLook {
    SearchLook {
        time: format_time(search.time_ms)[11..19].to_string(),
        from: search.origin.name().to_string(),
        took: output::ms(search.elapsed_ms),
        choosing: output::ms(search.candidates_ms),
        read: format!(
            "{} / {}",
            output::number(search.searched_files),
            output::number(search.corpus_files)
        ),
        found: format!(
            "{} lines, {} files{}",
            output::number(search.matched_lines),
            output::number(search.files),
            if search.truncated { " (cut)" } else { "" }
        ),
        bytes: format!("{:.0} KB", search.bytes_read as f64 / 1024.0),
        query: search.query.clone(),
    }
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
