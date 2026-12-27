//! The preview pane: clicking a result shows its whole file beside the
//! results, coloured by language and scrolled to the line, without waiting
//! for an editor to start. From there the file opens in the editor at the
//! cursor's line. Each tab has its own preview, and its pane can be hidden
//! and shown again from the title bar.

use std::path::PathBuf;
use std::sync::Arc;

use crate::entity::*;

use crate::state::app::{SearchApp, full_path};
use dowse_core::engine::preview::{self, FilePreview};
use dowse_core::engine::repo::RepoInfo;
use dowse_core::engine::search::FileMatch;

pub struct Preview {
    pub repo: Arc<RepoInfo>,
    /// Relative to the repository root, `/`-separated.
    pub path: String,
    pub language: Option<&'static str>,
    pub state: PreviewState,
    /// Where to go once the file is loaded.
    target: Option<RevealTarget>,
    /// The cursor, as a byte offset into the text.
    cursor: usize,
    /// Counts the times the cursor was put somewhere from outside the
    /// editor, which then scrolls to it.
    reveals: u64,
    task: Option<Task<()>>,
}

#[derive(Clone, Copy)]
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

pub enum PreviewState {
    Loading,
    Ready(Arc<FilePreview>),
    Failed(String),
}

impl Preview {
    fn shows(&self, repo: &RepoInfo, path: &str) -> bool {
        self.repo.id == repo.id && self.path == path
    }

    pub fn shows_file(&self, file: &FileMatch) -> bool {
        self.shows(&file.repo, &file.path)
    }

    pub fn loaded(&self) -> Option<&Arc<FilePreview>> {
        match &self.state {
            PreviewState::Ready(loaded) => Some(loaded),
            _ => None,
        }
    }

    pub fn current_line(&self) -> usize {
        match (self.loaded(), self.target) {
            (Some(file), _) => file.line_at_offset(self.cursor),
            (None, Some(RevealTarget::Line(line))) => line,
            (None, _) => 1,
        }
    }

    pub fn current_offset(&self) -> usize {
        self.cursor
    }

    pub fn reveals(&self) -> u64 {
        self.reveals
    }

    fn select(&mut self, line: usize) {
        self.go_to(RevealTarget::Line(line));
    }

    pub fn select_match(&mut self, offset: usize) {
        self.go_to(RevealTarget::Offset(offset));
    }

    fn go_to(&mut self, target: RevealTarget) {
        self.target = Some(target);
        self.reach_target();
    }

    /// Put the cursor where it was asked to go, once the file is there.
    fn reach_target(&mut self) {
        if let (Some(target), Some(file)) = (self.target, self.loaded()) {
            self.cursor = target.offset(file);
            self.target = None;
            self.reveals += 1;
        }
    }

    /// Show `loaded`, keeping the cursor on its line when the text changed
    /// under it.
    fn show(&mut self, loaded: FilePreview) {
        let same_text = self
            .loaded()
            .is_some_and(|previous| Arc::ptr_eq(&previous.text, &loaded.text));
        if !same_text && self.target.is_none() {
            self.target = Some(RevealTarget::Line(self.current_line()));
        }
        self.state = PreviewState::Ready(Arc::new(loaded));
        self.reach_target();
    }

    fn select_edge(&mut self, forward: bool) {
        self.go_to(if forward {
            RevealTarget::FirstMatch
        } else {
            RevealTarget::LastMatch
        });
    }
}

impl SearchApp {
    /// Preview a result the user picked. Another file than the one shown is
    /// a step, as following a link is; another line of it is not.
    pub fn pick_hit(
        &mut self,
        repo: Arc<RepoInfo>,
        path: String,
        language: Option<&'static str>,
        line: usize,
        cx: &mut Context<Self>,
    ) {
        let tab = self.tab();
        if !tab
            .preview
            .as_ref()
            .is_some_and(|preview| preview.shows(&repo, &path))
        {
            self.note_view();
        }
        self.preview_hit(repo, path, language, line, cx);
    }

    /// Show `path` of `repo` in the current tab's preview, at `line`.
    pub fn preview_hit(
        &mut self,
        repo: Arc<RepoInfo>,
        path: String,
        language: Option<&'static str>,
        line: usize,
        cx: &mut Context<Self>,
    ) {
        // Looking at a result makes its search a step to come back to.
        self.settle_search();
        let tab = self.tab_mut();
        tab.preview_open = true;
        if let Some(preview) = tab.preview.as_mut()
            && preview.shows(&repo, &path)
        {
            preview.select(line);
            cx.notify();
            return;
        }
        tab.preview = Some(Preview {
            repo,
            path,
            language,
            state: PreviewState::Loading,
            target: Some(RevealTarget::Line(line)),
            cursor: 0,
            reveals: 0,
            task: None,
        });
        self.load_preview(self.active_tab, true, cx);
    }

    /// Read the file and mark the current query without replacing an unchanged
    /// editor buffer, so its selection and scroll survive search refreshes.
    pub fn load_preview(&mut self, index: usize, reveal: bool, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        let tab_id = tab.id;
        let matcher = tab.results.as_ref().map(|results| results.matcher.clone());
        let Some(preview) = tab.preview.as_mut() else {
            return;
        };
        if reveal && preview.target.is_none() {
            preview.select(preview.current_line());
        }
        let file = full_path(&preview.repo.root, &preview.path);
        let previous = preview.loaded().cloned();
        let (repo, path) = (preview.repo.clone(), preview.path.clone());
        preview.task = Some(cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_spawn(move || {
                    let file = preview::load(&file, None)?;
                    let source = previous
                        .as_deref()
                        .filter(|previous| previous.text == file.text)
                        .unwrap_or(&file);
                    Ok::<_, String>(source.with_matches(matcher.as_ref()))
                })
                .await;
            this.update(cx, |this, cx| {
                let Some(preview) = this
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.id == tab_id)
                    .and_then(|tab| tab.preview.as_mut())
                    .filter(|preview| preview.shows(&repo, &path))
                else {
                    return;
                };
                match loaded {
                    Ok(loaded) => preview.show(loaded),
                    Err(error) => preview.state = PreviewState::Failed(error),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Where the previewed file is: its repository's folder and its path.
    pub fn previewed(&self) -> Option<(PathBuf, String)> {
        let preview = self.tab().preview.as_ref()?;
        Some((preview.repo.root.clone(), preview.path.clone()))
    }

    pub fn close_preview(&mut self, cx: &mut Context<Self>) {
        let tab = self.tab_mut();
        tab.preview = None;
        tab.preview_open = false;
        cx.notify();
    }

    /// Hide the preview pane, keeping its file, or show it again.
    pub fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        let tab = self.tab_mut();
        tab.preview_open = !tab.preview_open;
        cx.notify();
    }

    /// Go to the next (or previous) match: within the previewed file, then
    /// on to the neighbouring result file, wrapping around.
    pub fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let offset = self
            .tab()
            .preview
            .as_ref()
            .map(|preview| preview.current_offset());
        let tab = self.tab_mut();
        let Some(results) = tab.results.as_ref() else {
            return;
        };
        let count = results.visible.len();
        if count == 0 {
            return;
        }
        let current = tab.preview.as_ref().and_then(|preview| {
            (0..count).find(|&i| results.file(i).is_some_and(|file| preview.shows_file(file)))
        });
        if let (Some(preview), Some(_)) = (tab.preview.as_mut(), current) {
            let Some(loaded) = preview.loaded().cloned() else {
                // Still loading; its matches are not known yet.
                return;
            };
            let target = offset.and_then(|offset| {
                if forward {
                    loaded.next_match(offset)
                } else {
                    loaded.previous_match(offset)
                }
            });
            if let Some(offset) = target {
                preview.select_match(offset);
                cx.notify();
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
        let (repo, path, language) = (file.repo.clone(), file.path.clone(), file.language);
        tab.scroll.reveal(next);
        self.preview_hit(repo, path, language, 1, cx);
        if let Some(preview) = self.tab_mut().preview.as_mut() {
            preview.select_edge(forward);
        }
    }

    /// Open the previewed file in the external editor at the native cursor.
    pub fn open_preview_in_editor(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = self.tab().preview.as_ref() else {
            return;
        };
        let (root, path, line) = (
            preview.repo.root.clone(),
            preview.path.clone(),
            preview.current_line(),
        );
        self.open_hit(&root, &path, line, cx);
    }

    /// The user moved the cursor in the preview.
    pub fn preview_cursor_moved(&mut self, offset: usize, cx: &mut Context<Self>) {
        if let Some(preview) = self.tab_mut().preview.as_mut()
            && preview.cursor != offset
        {
            preview.cursor = offset;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests;
