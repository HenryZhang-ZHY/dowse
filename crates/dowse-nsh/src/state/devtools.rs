//! What the developer tools window shows (`Ctrl+Shift+I` or `F12`, or
//! `dowse dev open`): the app's log as it is written, its key metrics, the
//! latest searches with what each cost, and the repositories the app has
//! open. One window serves the whole app, whichever window opened it.

use std::time::Duration;

use nsh_core::element::desktop::WindowRef;

use crate::entity::*;
use crate::state::field::TextField;
use crate::state::hub::{RepoHub, RepoView};
use crate::state::toasts::Toasts;
use crate::state::windows::Windows;
use crate::system;
use dowse::cli::output;
use dowse::diagnostics::log::{self as app_log, BUFFER_CAPACITY, LogEntry, LogLevel};
use dowse::diagnostics::metrics::{MetricsSnapshot, metrics};

/// How often the window picks up new log records and metrics.
const REFRESH_INTERVAL: Duration = Duration::from_millis(500);
/// Log records copied with the diagnostics.
const COPIED_RECORDS: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Logs,
    Metrics,
    Searches,
}

impl Page {
    pub const ALL: [Self; 3] = [Self::Logs, Self::Metrics, Self::Searches];

    pub fn label(self) -> &'static str {
        match self {
            Self::Logs => "Logs",
            Self::Metrics => "Metrics",
            Self::Searches => "Searches",
        }
    }
}

pub struct DevTools {
    pub page: Page,
    /// The least severe level shown.
    pub level: LogLevel,
    pub filter: TextField,
    /// Every record kept, oldest first, and those shown, by index.
    entries: Vec<LogEntry>,
    shown: Vec<usize>,
    /// Keep the newest record in view.
    pub follow: bool,
    pub snapshot: MetricsSnapshot,
    pub repos: Vec<RepoView>,
    pub toasts: Entity<Toasts>,
    _refresh: Task<()>,
}

/// The open developer tools window, if any.
struct DevToolsWindow(Option<WindowRef>);

pub fn init(cx: &mut App) {
    cx.set_global(DevToolsWindow(None));
}

/// Focus the developer tools window, opening it first when need be.
pub fn open(cx: &mut App) {
    if let Some(window) = cx.global(|open: &DevToolsWindow| open.0.clone()) {
        window.focus();
        return;
    }
    let host = Windows::host(cx);
    let tools = cx.new(DevTools::new);
    match (host.devtools)(&tools) {
        Some(window) => {
            log::info!("opened the developer tools");
            cx.set_global(DevToolsWindow(Some(window)));
        }
        None => log::error!("could not open the developer tools"),
    }
}

/// Close the developer tools window, if open.
pub fn close(cx: &mut App) {
    if let Some(window) = cx.global_mut(|open: &mut DevToolsWindow| open.0.take()) {
        window.close();
    }
}

/// The developer tools window closed.
pub fn closed(cx: &mut App) {
    cx.set_global(DevToolsWindow(None));
    Windows::quit_if_unused(cx);
}

pub fn is_open(cx: &App) -> bool {
    cx.global(|open: &DevToolsWindow| open.0.is_some())
}

impl DevTools {
    fn new(cx: &mut Context<Self>) -> Self {
        let refresh = cx.spawn(async move |this, cx| {
            while this.update(cx, |this, cx| this.refresh(cx)).is_ok() {
                cx.timer(REFRESH_INTERVAL).await;
            }
        });
        Self {
            page: Page::Logs,
            level: LogLevel::Info,
            filter: TextField::new(""),
            entries: Vec::new(),
            shown: Vec::new(),
            follow: true,
            snapshot: MetricsSnapshot::default(),
            repos: Vec::new(),
            toasts: cx.new(|_| Toasts::default()),
            _refresh: refresh,
        }
    }

    /// Pick up records logged since the last look, and the latest metrics.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let after = self.entries.last().map_or(0, |entry| entry.seq);
        let new = app_log::buffer().since(after, LogLevel::Trace, usize::MAX);
        let logs_changed = !new.is_empty();
        if logs_changed {
            self.entries.extend(new);
            let excess = self.entries.len().saturating_sub(BUFFER_CAPACITY);
            self.entries.drain(..excess);
            self.refilter(cx);
        }
        self.snapshot = metrics().snapshot();
        self.repos = RepoHub::global(cx).read(cx).open_views();
        if logs_changed || self.page != Page::Logs {
            cx.notify();
        }
    }

    /// Choose the records to show again, as when the filter changed.
    pub fn refilter(&mut self, cx: &mut Context<Self>) {
        let needle = self.filter.value().to_lowercase();
        self.shown = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.level <= self.level)
            .filter(|(_, entry)| {
                needle.is_empty()
                    || entry.message.to_lowercase().contains(&needle)
                    || entry.target.to_lowercase().contains(&needle)
            })
            .map(|(index, _)| index)
            .collect();
        cx.notify();
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    pub fn shown_count(&self) -> usize {
        self.shown.len()
    }

    /// The record shown at `row`.
    pub fn shown_entry(&self, row: usize) -> Option<&LogEntry> {
        self.entries.get(*self.shown.get(row)?)
    }

    pub fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    pub fn set_level(&mut self, level: LogLevel, cx: &mut Context<Self>) {
        self.level = level;
        self.refilter(cx);
    }

    pub fn set_follow(&mut self, follow: bool, cx: &mut Context<Self>) {
        self.follow = follow;
        cx.notify();
    }

    /// Status, metrics and the latest log records as text, for a bug report
    /// or an agent to read.
    fn diagnostics(&self, cx: &App) -> String {
        let config = Windows::config(cx);
        let mut text = format!(
            "dowse {} (nsh edition) on {} ({})\nsettings: {}\nlog: {}\nwindows: {}\n\n",
            dowse::app::VERSION,
            std::env::consts::OS,
            std::env::consts::ARCH,
            config.root().display(),
            app_log::log_file(&config.logs_dir()).display(),
            Windows::count(cx),
        );
        text.push_str(&output::metrics_text(&self.snapshot));
        text.push_str("\nrepositories:\n");
        for repo in &self.repos {
            text.push_str(&format!("  {}: {}\n", repo.info.name, repo.index_summary()));
        }
        text.push_str("\nlatest log records:\n");
        let skip = self.entries.len().saturating_sub(COPIED_RECORDS);
        for entry in &self.entries[skip..] {
            text.push_str(&output::log_line(entry, output::Style::default()));
        }
        text
    }

    pub fn copy_diagnostics(&mut self, cx: &mut Context<Self>) {
        system::copy(self.diagnostics(cx));
        self.toasts.update(cx, |toasts, cx| {
            toasts.push("Copied the diagnostics".into(), false, cx)
        });
    }

    pub fn show_log_file(&self, cx: &App) {
        let config = Windows::config(cx);
        system::reveal(app_log::log_file(&config.logs_dir()));
    }
}
