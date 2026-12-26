//! The previewed file beside the results: its place, its matches to step
//! through, and its text in a read-only editor.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use nsh_base::{
    Editor, EditorApi, EditorDecoration, EditorPosition, EditorRange, EditorSelection, editor,
    h_resizable, resizable_panel,
};
use nsh_core::prelude::*;

use super::Win;
use super::commands::Cmd;
use super::results::{path_line, repo_chip};
use crate::state::app::full_path;
use crate::state::preview::{Preview, PreviewState};
use crate::ui::*;
use dowse::app::format;
use dowse::engine::preview::FilePreview;
use dowse::engine::repo::RepoInfo;

/// The preview pane's starting width.
const WIDTH: f32 = 720.;

/// `results`, and beside them the preview while it is open, with a divider
/// to share the room.
pub fn beside(win: Win, results: impl IntoElement) -> impl IntoElement {
    let open = computed(move || win.get(|app| app.tab().preview_open));
    h_resizable()
        .flex_1()
        .min_w_0()
        .handle_accessibility_label("Resize the preview")
        .handle_style(|s| s.bg(theme::border()))
        .child(resizable_panel().min_size(px(320.)).child(results))
        .child(
            resizable_panel()
                .size(px(WIDTH))
                .min_size(px(360.))
                .visible(move || open.get())
                .child(when(move || open.get(), move || pane(win))),
        )
}

/// The file shown. Its text is a part of its own, which comes later.
#[derive(Clone, PartialEq)]
struct Place {
    tab: usize,
    repo: Arc<RepoInfo>,
    path: String,
}

fn pane(win: Win) -> impl IntoElement {
    view().flex_1().min_w_0().child(region(
        move || {
            win.get(|app| {
                let tab = app.tab();
                tab.preview.as_ref().map(|preview| Place {
                    tab: tab.id,
                    repo: preview.repo.clone(),
                    path: preview.path.clone(),
                })
            })
        },
        move |place| match place {
            Some(place) => vec![
                header(win, &place).into_element(),
                body(win, place.path).into_element(),
            ],
            None => vec![
                empty_state(
                    Icon::PanelRight,
                    theme::muted(),
                    "Nothing to preview",
                    "Click a line in the results to show its file here.",
                )
                .into_element(),
            ],
        },
    ))
}

/// Something of the preview shown, in a binding.
fn of<R>(win: Win, f: impl FnOnce(&Preview) -> R) -> Option<R> {
    win.get(|app| app.tab().preview.as_ref().map(f))
}

fn header(win: Win, place: &Place) -> impl IntoElement {
    let (copied, revealed) = (place.clone(), place.clone());
    let loaded = move || of(win, |preview| preview.loaded().is_some()).unwrap_or(false);
    row()
        .flex_none()
        .gap_2()
        .px_3()
        .h(px(38.))
        .bg(theme::secondary())
        .border_b_1()
        .border_color(theme::border())
        .child(repo_chip(&place.repo))
        .child(path_line(&place.path))
        .child(when(move || !position(win).is_empty(), move || steps(win)))
        .child(
            text_button(
                Kind::Primary,
                Scale::Small,
                Some(Icon::SquareArrowOutUpRight),
                "Open in Editor",
                move || win.act(|app, cx| app.open_preview_in_editor(cx)),
            )
            .disabled(move || !loaded())
            .tooltip(tip(move || {
                let line = of(win, Preview::current_line).unwrap_or(1);
                format!("Open at cursor line {line}")
            })),
        )
        .child(
            row()
                .flex_none()
                .child(icon_button(
                    Icon::Copy,
                    Scale::Small,
                    "Copy path",
                    move || {
                        let path = full_path(&copied.repo.root, &copied.path);
                        win.act(|app, cx| app.copy_path(&path.to_string_lossy(), cx))
                    },
                ))
                .child(icon_button(
                    Icon::FolderOpen,
                    Scale::Small,
                    "Reveal in file manager",
                    move || win.get(|app| app.reveal(&revealed.repo.root, &revealed.path)),
                ))
                .child(icon_button(
                    Icon::Close,
                    Scale::Small,
                    Cmd::ClosePreview.tip("Close preview"),
                    move || win.act(|app, cx| app.close_preview(cx)),
                )),
        )
}

/// Which match the cursor is on; empty when the file has none.
fn position(win: Win) -> String {
    of(win, |preview| {
        let loaded = preview.loaded()?;
        let total = loaded.matches.len();
        if total == 0 {
            return None;
        }
        Some(match loaded.match_ordinal(preview.current_offset()) {
            Some(ordinal) => format!("{ordinal} of {}", format::count(total)),
            None => format::plural(total, "match", "matches"),
        })
    })
    .flatten()
    .unwrap_or_default()
}

fn steps(win: Win) -> impl IntoElement {
    let step = move |glyph, label, cmd: Cmd| {
        icon_button(glyph, Scale::Small, cmd.tip(label), move || {
            win.act(|app, cx| cmd.run(app, cx))
        })
    };
    row()
        .flex_none()
        .child(note(move || position(win)).tabular_nums().pr_1())
        .child(step(Icon::ChevronUp, "Previous match", Cmd::PreviousMatch))
        .child(step(Icon::ChevronDown, "Next match", Cmd::NextMatch))
}

/// What the pane shows of the file.
#[derive(Clone)]
enum Content {
    Loading,
    Failed(String),
    Text(Arc<FilePreview>),
}

impl PartialEq for Content {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Loading, Self::Loading) => true,
            (Self::Failed(one), Self::Failed(other)) => one == other,
            // Another search of the same text marks other matches in it.
            (Self::Text(one), Self::Text(other)) => Arc::ptr_eq(&one.text, &other.text),
            _ => false,
        }
    }
}

fn body(win: Win, path: String) -> impl IntoElement {
    region(
        move || {
            of(win, |preview| match &preview.state {
                PreviewState::Loading => Content::Loading,
                PreviewState::Failed(error) => Content::Failed(error.clone()),
                PreviewState::Ready(file) => Content::Text(file.clone()),
            })
            .unwrap_or(Content::Loading)
        },
        move |content| match content {
            Content::Loading => view()
                .flex_1()
                .items_center()
                .justify_center()
                .child(spinner(20.))
                .into_element(),
            Content::Failed(error) => empty_state(
                Icon::TriangleAlert,
                theme::muted(),
                "Can't preview this file",
                error,
            )
            .into_element(),
            Content::Text(file) => text_of(win, &path, &file).into_element(),
        },
    )
}

fn loaded(win: Win) -> Option<Arc<FilePreview>> {
    of(win, |preview| preview.loaded().cloned()).flatten()
}

fn text_of(win: Win, path: &str, file: &Arc<FilePreview>) -> impl IntoElement {
    let handle = component_ref::<Editor>();
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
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
