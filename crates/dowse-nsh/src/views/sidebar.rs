//! The facets of the results, which narrow them.

use nsh_core::prelude::*;

use super::Win;
use super::scope::section_title;
use crate::ui::*;
use dowse::app::format;
use dowse::engine::facets::FacetKind;

const WIDTH: f32 = 240.;
/// Facet values listed per section.
const ROWS: usize = 30;

/// A section as it is drawn: which value is chosen is each row's own.
#[derive(Clone, PartialEq)]
struct Section {
    kind: FacetKind,
    entries: Vec<(String, usize)>,
    hidden: usize,
}

fn sections(win: Win) -> Option<Vec<Section>> {
    win.get(|app| {
        let results = app.tab().results.as_ref()?;
        let sections = results.facets.sections.iter();
        Some(
            sections
                .filter(|(_, entries)| !entries.is_empty())
                .map(|(kind, entries)| Section {
                    kind: kind.clone(),
                    entries: entries.iter().take(ROWS).cloned().collect(),
                    hidden: entries.len().saturating_sub(ROWS),
                })
                .collect(),
        )
    })
}

pub fn sidebar(win: Win) -> impl IntoElement {
    view()
        .flex_none()
        .w(px(WIDTH))
        .border_r_1()
        .border_color(theme::border())
        .bg(theme::sidebar())
        .child(scrolling(view().gap_5().p_3().child(region(
            move || sections(win),
            move |sections| match sections {
                Some(sections) => sections
                    .into_iter()
                    .map(|section| facets(win, section).into_element())
                    .collect::<Vec<_>>(),
                None => vec![
                    text("Filters appear here once a search finds matches. They narrow the results without changing which repositories are searched.")
                        .text_sm()
                        .text_color(theme::muted())
                        .into_element(),
                ],
            },
        ))))
}

fn facets(win: Win, section: Section) -> impl IntoElement {
    let Section {
        kind,
        entries,
        hidden,
    } = section;
    let (filtered, cleared) = (kind.clone(), kind.clone());
    let title = kind.title();
    let clear = when(
        move || win.get(|app| app.tab().facet_filter.get(&filtered).is_some()),
        move || {
            let kind = cleared.clone();
            link_button("Clear", move || {
                win.act(|app, cx| app.clear_facet(&kind, cx))
            })
            .text_xs()
        },
    );
    view()
        .gap(px(2.))
        .child(
            row()
                .px_2()
                .pb_1()
                .child(section_title(title).flex_1())
                .child(clear),
        )
        .children(
            entries
                .into_iter()
                .map(|(value, count)| facet(win, kind.clone(), value, count))
                .collect::<Vec<_>>(),
        )
        .children((hidden > 0).then(|| {
            note(format!("+{} more", format::count(hidden)))
                .px_2()
                .pt_1()
        }))
}

fn facet(win: Win, kind: FacetKind, value: String, count: usize) -> impl IntoElement {
    let label = kind.display(&value).to_string();
    let (of, is) = (kind.clone(), value.clone());
    let chosen =
        computed(move || win.get(|app| app.tab().facet_filter.get(&of) == Some(is.as_str())));
    row()
        .role(AccessibilityRole::Button)
        .label(format!("{label}, {count}"))
        .accessibility_state(move || AccessibilityState {
            selected: chosen.get(),
            ..Default::default()
        })
        .gap_2()
        .px_2()
        .py_1()
        .rounded(theme::RADIUS)
        .cursor_pointer()
        .hover(|s| s.bg(theme::accent()))
        .style_when(move || chosen.get(), |s| s.bg(theme::accent()))
        .on_press(move || {
            let (kind, value) = (kind.clone(), value.clone());
            win.act(|app, cx| app.toggle_facet(kind, value, cx))
        })
        .child(line(label).flex_1().text_sm().style_when(
            move || chosen.get(),
            |s| s.font_weight(FontWeight::SEMIBOLD),
        ))
        .child(note(format::count(count)).flex_none())
}
