//! What the developer tools window shows (`Ctrl+Shift+I` or `F12`, or
//! `dowse dev open`): the app's log as it is written, its key metrics, the
//! latest searches with what each cost, and the repositories the app has
//! open. One window serves the whole app, whichever window opened it.

use std::time::Duration;

use nsh_core::prelude::*;

use crate::state::field::TextField;
use crate::state::frames::FrameId;
use crate::state::hub::RepoView;
use crate::state::toasts::Toasts;
use crate::state::work::{act, dispose_after_views};
use crate::state::{frames, hub, windows};
use crate::system;
use dowse_core::cli::output;
use dowse_core::diagnostics::log::{self as app_log, BUFFER_CAPACITY, LogEntry, LogLevel};
use dowse_core::diagnostics::metrics::{MetricsSnapshot, metrics};

/// How often the window picks up new log records and metrics.
const REFRESH_INTERVAL: Duration = Duration::from_millis(500);
/// Log records copied with the diagnostics.
const COPIED_RECORDS: usize = 300;

/// A page of the developer tools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum Page {
    #[default]
    Logs,
    Metrics,
    Searches,
}

/// What the developer tools window shows.
#[derive(Clone, Copy)]
pub struct DevTools {
    owner: Owner,
    pub page: Signal<Page>,
    /// The least severe level shown.
    pub level: Signal<LogLevel>,
    pub filter: TextField,
    /// Every record kept, oldest first.
    entries: Signal<Vec<LogEntry>>,
    /// Those shown, by index.
    shown: Memo<Vec<usize>>,
    /// Keep the newest record in view.
    pub follow: Signal<bool>,
    pub metrics: Signal<Metrics>,
    pub toasts: Toasts,
}

/// How the app does, as of the last look.
#[derive(Clone, Default)]
pub struct Metrics {
    pub snapshot: MetricsSnapshot,
    pub repos: Vec<RepoView>,
}

/// The developer tools window, if it is open.
#[derive(Clone, Copy)]
pub struct DevToolsWindow(Signal<Option<DevTools>>);

impl DevToolsWindow {
    pub fn new() -> Self {
        Self(signal_with(None, SignalEquals::Never))
    }

    /// What the open developer tools window shows.
    pub fn current(self) -> Option<DevTools> {
        self.0.get()
    }

    pub fn is_open(self) -> bool {
        self.current().is_some()
    }

    /// Focus the developer tools window, opening it first when need be.
    pub fn open(self) {
        if self.is_open() {
            frames().focus(FrameId::DevTools);
            return;
        }
        self.0.set(Some(DevTools::new()));
        frames().open(FrameId::DevTools, 0);
        log::info!("opened the developer tools");
    }

    /// Close the developer tools window, if open.
    pub fn close(self) {
        if let Some(tools) = self.current() {
            self.0.set(None);
            frames().close(FrameId::DevTools);
            dispose_after_views(tools.owner);
        }
    }

    /// The user closed the developer tools window.
    pub fn closed(self) {
        self.close();
        windows().quit_if_unused();
    }
}

impl DevTools {
    fn new() -> Self {
        let (_, tools) = Owner::detached().run(|| nsh_core::element::create_root(Self::make));
        tools
    }

    fn make() -> Self {
        let level = signal(LogLevel::Info);
        let filter = TextField::new("");
        let entries: Signal<Vec<LogEntry>> = signal_with(Vec::new(), SignalEquals::Never);
        let tools = Self {
            owner: Owner::current(),
            page: signal(Page::Logs),
            level,
            filter,
            entries,
            shown: computed(move || {
                let needle = filter.value().to_lowercase();
                let holds = |text: &str| text.to_lowercase().contains(&needle);
                let level = level.get();
                entries.with(|entries| {
                    entries
                        .iter()
                        .enumerate()
                        .filter(|(_, entry)| entry.level <= level)
                        .filter(|(_, entry)| {
                            needle.is_empty() || holds(&entry.message) || holds(&entry.target)
                        })
                        .map(|(index, _)| index)
                        .collect()
                })
            }),
            follow: signal(true),
            metrics: signal_with(Metrics::default(), SignalEquals::Never),
            toasts: Toasts::new(),
        };
        spawn(async move {
            loop {
                act(|| tools.refresh());
                timer(REFRESH_INTERVAL).await;
            }
        });
        tools
    }

    /// Pick up records logged since the last look, and the latest metrics.
    fn refresh(self) {
        let after = self
            .entries
            .with(|entries| entries.last().map_or(0, |entry| entry.seq));
        let new = app_log::buffer().since(after, LogLevel::Trace, usize::MAX);
        if !new.is_empty() {
            self.entries.update(|entries| {
                entries.extend(new);
                let excess = entries.len().saturating_sub(BUFFER_CAPACITY);
                entries.drain(..excess);
            });
        }
        self.metrics.set(Metrics {
            snapshot: metrics().snapshot(),
            repos: hub().open_views(),
        });
    }

    pub fn entry_count(self) -> usize {
        self.entries.with(Vec::len)
    }

    pub fn shown_count(self) -> usize {
        self.shown.with(Vec::len)
    }

    /// The record shown at `row`.
    pub fn shown_entry(self, row: usize) -> Option<LogEntry> {
        let index = self.shown.with(|shown| shown.get(row).copied())?;
        self.entries.with(|entries| entries.get(index).cloned())
    }

    /// Status, metrics and the latest log records as text, for a bug report
    /// or an agent to read.
    fn diagnostics(self) -> String {
        let config = windows().config();
        let mut text = format!(
            "dowse {} on {} ({})\nsettings: {}\nlog: {}\nwindows: {}\n\n",
            dowse_core::app::VERSION,
            std::env::consts::OS,
            std::env::consts::ARCH,
            config.root().display(),
            app_log::log_file(&config.logs_dir()).display(),
            windows().count(),
        );
        let Metrics { snapshot, repos } = self.metrics.get();
        text.push_str(&output::metrics_text(&snapshot));
        text.push_str("\nrepositories:\n");
        for repo in &repos {
            text.push_str(&format!("  {}: {}\n", repo.info.name, repo.index_summary()));
        }
        text.push_str("\nlatest log records:\n");
        self.entries.with(|entries| {
            for entry in &entries[entries.len().saturating_sub(COPIED_RECORDS)..] {
                text.push_str(&output::log_line(entry, output::Style::default()));
            }
        });
        text
    }

    pub fn copy_diagnostics(self) {
        system::copy(self.diagnostics());
        self.toasts.push("Copied the diagnostics".into(), false);
    }

    pub fn show_log_file(self) {
        system::reveal(app_log::log_file(&windows().config().logs_dir()));
    }
}
