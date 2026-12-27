//! The text of the previewed file, in a read-only editor.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use nsh_base::{
    Editor, EditorApi, EditorDecoration, EditorPosition, EditorRange, EditorSelection, editor,
};
use nsh_core::prelude::*;

use super::ui::*;
use super::{Win, WindowProps, of_window};
use crate::state::preview::Preview;
use dowse::engine::preview::FilePreview;
use dowse::engine::search::TAB_WIDTH;

/// A file's text to show. Another search of the same text marks other
/// matches in it, which is no reason to make the editor again.
#[derive(Clone)]
struct Shown {
    tab: usize,
    path: String,
    file: Arc<FilePreview>,
}

impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        self.tab == other.tab
            && self.path == other.path
            && Arc::ptr_eq(&self.file.text, &other.file.text)
    }
}

/// The previewed file's text with its matches marked, scrolled to the one
/// chosen.
#[component]
pub fn PreviewText(props: WindowProps) -> impl IntoElement {
    of_window(props.window, |win| {
        view().flex_1().min_h_0().child(region(
            move || {
                win.get(|app| {
                    let tab = app.tab();
                    let preview = tab.preview.as_ref()?;
                    Some(Shown {
                        tab: tab.id,
                        path: preview.path.clone(),
                        file: preview.loaded()?.clone(),
                    })
                })
            },
            move |shown| shown.map(|shown| text_of(win, shown)),
        ))
    })
}

/// Something of the preview shown, in a binding.
fn of<R>(win: Win, f: impl FnOnce(&Preview) -> R) -> Option<R> {
    win.get(|app| app.tab().preview.as_ref().map(f))
}

fn loaded(win: Win) -> Option<Arc<FilePreview>> {
    of(win, |preview| preview.loaded().cloned()).flatten()
}

fn text_of(win: Win, Shown { path, file, .. }: Shown) -> impl IntoElement {
    let handle = component_ref::<Editor>();
    let name = path.rsplit('/').next().unwrap_or(&path).to_string();
    // The editor reports where it is put too, which is no move of the user's.
    let placing = Rc::new(Cell::new(false));
    let placed = placing.clone();
    effect(move || {
        if of(win, Preview::reveals).is_none() {
            return;
        }
        let placing = placing.clone();
        nsh_core::element::after_render(move || {
            let (Some(file), Some(offset), Some(api)) = (
                loaded(win),
                of(win, Preview::current_offset),
                handle.api::<EditorApi>(),
            ) else {
                return;
            };
            let at = position_at(&file, offset);
            placing.set(true);
            api.set_selections(vec![EditorSelection::new(at, at)]);
            api.reveal_position(at, true);
            placing.set(false);
        });
    });
    editor()
        .component_ref(&handle)
        .flex_1()
        .min_h_0()
        .default_value(SharedString::from(file.text.to_string()))
        .language(SharedString::from(name))
        .accessibility_label("Preview")
        .read_only(true)
        .line_numbers(true)
        .folding(false)
        .tab_size(TAB_WIDTH as u32)
        .font_family(SharedString::from(theme::MONO))
        .font_size(theme::MONO_SIZE)
        .decorations(move || loaded(win).map_or_else(Vec::new, |file| matches(&file)))
        .on_selection_change(move |selections: &Vec<EditorSelection>| {
            if placed.get() {
                return;
            }
            let (Some(file), Some(selection)) = (loaded(win), selections.first()) else {
                return;
            };
            let offset = offset_at(&file, selection.head);
            win.act(|app, cx| app.preview_cursor_moved(offset, cx));
        })
}

fn matches(file: &FilePreview) -> Vec<EditorDecoration> {
    file.highlights
        .iter()
        .map(|range| {
            let mut mark = EditorDecoration::default();
            mark.range =
                EditorRange::new(position_at(file, range.start), position_at(file, range.end));
            mark.class = Some("bg-[#facc158c] dark:bg-[#facc1566]".into());
            mark.font_weight = Some(FontWeight::SEMIBOLD);
            mark
        })
        .collect()
}

/// The editor counts lines from 0 and columns in UTF-16 units; the state
/// counts bytes.
fn position_at(file: &FilePreview, offset: usize) -> EditorPosition {
    let line = file.line_starts.partition_point(|start| *start <= offset) - 1;
    let before = &file.text[file.line_starts[line]..offset];
    EditorPosition::new(line as u32, before.encode_utf16().count() as u32)
}

fn offset_at(file: &FilePreview, position: EditorPosition) -> usize {
    let Some(&start) = file.line_starts.get(position.line as usize) else {
        return file.text.len();
    };
    let mut left = position.column as usize;
    for (at, letter) in file.text[start..].char_indices() {
        if left == 0 || letter == '\n' {
            return start + at;
        }
        left = left.saturating_sub(letter.len_utf16());
    }
    file.text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> FilePreview {
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        FilePreview {
            text: text.into(),
            line_starts,
            ..Default::default()
        }
    }

    #[test]
    fn columns_count_utf16_units() {
        let file = file("a\né𝕏b\n");
        let b = file.text.find('b').unwrap();
        assert_eq!(position_at(&file, b), EditorPosition::new(1, 3));
        assert_eq!(offset_at(&file, EditorPosition::new(1, 3)), b);
    }

    #[test]
    fn a_column_past_the_line_is_its_end() {
        let file = file("ab\ncd");
        assert_eq!(offset_at(&file, EditorPosition::new(0, 9)), 2);
        assert_eq!(offset_at(&file, EditorPosition::new(1, 9)), 5);
        assert_eq!(offset_at(&file, EditorPosition::new(7, 0)), 5);
    }

    #[test]
    fn every_offset_survives_the_way_there_and_back() {
        let file = file("fn é() {\n\t\"𝕏\"\n}\n");
        for (offset, _) in file.text.char_indices() {
            assert_eq!(offset_at(&file, position_at(&file, offset)), offset);
        }
    }
}
