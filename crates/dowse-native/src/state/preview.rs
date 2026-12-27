//! The preview pane: clicking a result shows its whole file beside the
//! results, coloured by language and scrolled to the line, without waiting
//! for an editor to start. From there the file opens in the editor at the
//! cursor's line. Each tab has its own preview, and its pane can be hidden
//! and shown again from the title bar.

use std::path::PathBuf;
use std::sync::Arc;

use nsh_core::prelude::*;

use crate::state::app::{SearchApp, full_path};
use crate::state::tabs::SearchTab;
use crate::state::work::{Slot, act, background};
use dowse_core::engine::preview::{self, FilePreview};
use dowse_core::engine::repo::RepoInfo;
use dowse_core::engine::search::FileMatch;

/// The preview of a tab. The cursor is apart from the file, which stays as
/// it is while the cursor moves.
#[derive(Clone, Copy)]
pub struct Preview {
    /// None while nothing is previewed; the rest means nothing then.
    pub file: Signal<Option<PreviewFile>>,
    pub state: Signal<PreviewState>,
    /// The cursor, as a byte offset into the text.
    cursor: Signal<usize>,
    /// Counts the times the cursor was put somewhere from outside the
    /// editor, which then scrolls to it.
    reveals: Signal<u64>,
    /// Where to go once the file is loaded.
    target: Signal<Option<RevealTarget>>,
    load: Slot,
}

/// A file that is previewed.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewFile {
    pub repo: Arc<RepoInfo>,
    /// Relative to the repository root, `/`-separated.
    pub path: String,
    pub language: Option<&'static str>,
}

impl PreviewFile {
    /// Whether this is `path` of the repository `repo`.
    fn is(&self, repo: &RepoInfo, path: &str) -> bool {
        self.repo.id == repo.id && self.path == path
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum RevealTarget {
    Line(usize),
    Offset(usize),
    FirstMatch,
    LastMatch,
}

impl RevealTarget {
    fn offset(self, file: &FilePreview) -> usize {
        match self {
            Self::Line(line) => file.match_offset(line),
            Self::Offset(offset) => offset.min(file.text.len()),
            Self::FirstMatch => file.matches.first().copied().unwrap_or(0),
            Self::LastMatch => file.matches.last().copied().unwrap_or(0),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PreviewState {
    Loading,
    Ready(Arc<FilePreview>),
    Failed(String),
}

/// The same preview, whatever it shows.
impl PartialEq for Preview {
    fn eq(&self, other: &Self) -> bool {
        self.file == other.file
    }
}

impl Preview {
    pub fn new() -> Self {
        Self {
            file: signal(None),
            state: signal(PreviewState::Loading),
            cursor: signal(0),
            reveals: signal(0),
            target: signal(None),
            load: Slot::new(),
        }
    }

    /// Preview nothing.
    pub fn close(self) {
        self.load.stop();
        self.file.set(None);
    }

    fn shows(self, repo: &RepoInfo, path: &str) -> bool {
        self.file
            .with(|file| file.as_ref().is_some_and(|file| file.is(repo, path)))
    }

    pub fn shows_file(self, file: &FileMatch) -> bool {
        self.shows(&file.repo, &file.path)
    }

    pub fn loaded(self) -> Option<Arc<FilePreview>> {
        self.state.with(|state| match state {
            PreviewState::Ready(loaded) => Some(loaded.clone()),
            _ => None,
        })
    }

    pub fn current_line(self) -> usize {
        match (self.loaded(), self.target.get()) {
            (Some(file), _) => file.line_at_offset(self.cursor.get()),
            (None, Some(RevealTarget::Line(line))) => line,
            (None, _) => 1,
        }
    }

    pub fn current_offset(self) -> usize {
        self.cursor.get()
    }

    pub fn reveals(self) -> u64 {
        self.reveals.get()
    }

    /// The user moved the cursor.
    pub fn cursor_moved(self, offset: usize) {
        self.cursor.set(offset);
    }

    pub fn select_match(self, offset: usize) {
        self.go_to(RevealTarget::Offset(offset));
    }

    fn go_to(self, target: RevealTarget) {
        self.target.set(Some(target));
        self.reach_target();
    }

    /// Put the cursor where it was asked to go, once the file is there.
    fn reach_target(self) {
        if let (Some(target), Some(file)) = (self.target.get(), self.loaded()) {
            self.cursor.set(target.offset(&file));
            self.target.set(None);
            self.reveals.update(|count| *count += 1);
        }
    }

    /// Show `loaded`, keeping the cursor on its line when the text changed
    /// under it.
    fn show(self, loaded: FilePreview) {
        let same_text = self
            .loaded()
            .is_some_and(|previous| Arc::ptr_eq(&previous.text, &loaded.text));
        if !same_text && self.target.get().is_none() {
            self.target
                .set(Some(RevealTarget::Line(self.current_line())));
        }
        self.state.set(PreviewState::Ready(Arc::new(loaded)));
        self.reach_target();
    }
}

impl SearchTab {
    /// Read the previewed file again, if there is one, and mark the current
    /// query without replacing an unchanged editor buffer, so its selection
    /// and scroll survive search refreshes.
    pub fn load_preview(self) {
        let preview = self.preview;
        let Some(PreviewFile { repo, path, .. }) = preview.file.get() else {
            return;
        };
        let file = full_path(&repo.root, &path);
        let previous = preview.loaded();
        let matcher = self
            .results
            .with(|results| Some(results.as_ref()?.found.matcher.clone()));
        preview.load.start(async move {
            let loaded = background(move || {
                let file = preview::load(&file, None)?;
                let source = previous
                    .as_deref()
                    .filter(|previous| previous.text == file.text)
                    .unwrap_or(&file);
                Ok::<_, String>(source.with_matches(matcher.as_ref()))
            })
            .await;
            act(|| match loaded {
                Ok(loaded) => preview.show(loaded),
                Err(error) => preview.state.set(PreviewState::Failed(error)),
            });
        });
    }
}

impl SearchApp {
    /// Preview a result the user picked. Another file than the one shown is
    /// a step, as following a link is; another line of it is not.
    pub fn pick_hit(self, file: PreviewFile, line: usize) {
        if !self.tab().preview.shows(&file.repo, &file.path) {
            self.note_view();
        }
        self.preview_hit(file, line);
    }

    /// Show `file` in the current tab's preview, at `line`.
    pub fn preview_hit(self, file: PreviewFile, line: usize) {
        // Looking at a result makes its search a step to come back to.
        self.settle_search();
        let tab = self.tab();
        tab.preview_open.set(true);
        if !tab.preview.shows(&file.repo, &file.path) {
            tab.preview.file.set(Some(file));
            tab.preview.state.set(PreviewState::Loading);
            tab.load_preview();
        }
        tab.preview.go_to(RevealTarget::Line(line));
    }

    /// Where the previewed file is: its repository's folder and its path.
    pub fn previewed(self) -> Option<(PathBuf, String)> {
        let file = self.tab().preview.file.get()?;
        Some((file.repo.root.clone(), file.path))
    }

    pub fn close_preview(self) {
        let tab = self.tab();
        tab.preview.close();
        tab.preview_open.set(false);
    }

    /// Hide the preview pane, keeping its file, or show it again.
    pub fn toggle_preview(self) {
        self.tab().preview_open.update(|open| *open = !*open);
    }

    /// Go to the next (or previous) match: within the previewed file, then
    /// on to the neighbouring result file, wrapping around.
    pub fn step_match(self, forward: bool) {
        let tab = self.tab();
        let Some(results) = tab.results.get() else {
            return;
        };
        let count = results.visible.len();
        if count == 0 {
            return;
        }
        let current = (0..count).find(|&index| {
            results
                .file(index)
                .is_some_and(|file| tab.preview.shows_file(file))
        });
        if current.is_some() {
            let Some(loaded) = tab.preview.loaded() else {
                // Still loading; its matches are not known yet.
                return;
            };
            let offset = tab.preview.current_offset();
            let target = if forward {
                loaded.next_match(offset)
            } else {
                loaded.previous_match(offset)
            };
            if let Some(offset) = target {
                tab.preview.select_match(offset);
                return;
            }
        }
        let next = match current {
            Some(current) if forward => (current + 1) % count,
            Some(current) => (current + count - 1) % count,
            None if forward => 0,
            None => count - 1,
        };
        let Some(file) = results.file(next) else {
            return;
        };
        tab.scroll.reveal(next);
        self.preview_hit(file.into(), 1);
        tab.preview.go_to(if forward {
            RevealTarget::FirstMatch
        } else {
            RevealTarget::LastMatch
        });
    }

    /// Open the previewed file in the external editor at the native cursor.
    pub fn open_preview_in_editor(self) {
        if let Some((root, path)) = self.previewed() {
            self.open_hit(&root, &path, self.tab().preview.current_line());
        }
    }
}

impl From<&FileMatch> for PreviewFile {
    fn from(file: &FileMatch) -> Self {
        Self {
            repo: file.repo.clone(),
            path: file.path.clone(),
            language: file.language,
        }
    }
}

#[cfg(test)]
mod tests;
