//! One tab per open search, each labelled with its query and how much it
//! found, and a button for another.

use nsh_core::prelude::*;

use super::Win;
use super::commands::Cmd;
use crate::state::app::SearchApp;
use crate::ui::*;
use dowse::app::format;

#[derive(Clone, Debug, PartialEq)]
struct Look {
    id: usize,
    label: String,
    active: bool,
    searching: bool,
    /// Lines found, or files for a query of only qualifiers.
    count: Option<String>,
    closable: bool,
}

fn looks(app: &SearchApp) -> Vec<Look> {
    let tabs = app.tabs.iter().enumerate();
    tabs.map(|(index, tab)| Look {
        id: tab.id,
        label: tab.label(),
        active: index == app.active_tab,
        searching: tab.searching,
        count: tab
            .results
            .as_ref()
            .filter(|_| !tab.searching)
            .map(|results| {
                let outcome = &results.outcome;
                format::count(if outcome.matched_lines > 0 {
                    outcome.matched_lines
                } else {
                    outcome.files.len()
                })
            }),
        closable: app.tabs.len() > 1,
    })
    .collect()
}

pub fn strip(win: Win) -> impl IntoElement {
    view()
        .flex_none()
        .bg(theme::secondary())
        .border_b_1()
        .border_color(theme::border())
        .child(
            scroll().horizontal().scrollbar(false).child(
                view()
                    .flex_row()
                    .items_end()
                    .gap(px(2.))
                    .px_2()
                    .pt(px(6.))
                    .role(AccessibilityRole::Tablist)
                    .child(each(
                        move || win.get(looks),
                        |look: &Look| look.id,
                        move |look, index| tab(win, look, index),
                    ))
                    .child(view().pb(px(3.)).pl_1().child(icon_button(
                        Icon::Plus,
                        Scale::Small,
                        Cmd::NewTab.tip("New search tab"),
                        move || win.act(|app, cx| app.open_tab(cx)),
                    ))),
            ),
        )
}

fn tab(win: Win, look: ReadSignal<Look>, index: ReadSignal<usize>) -> impl IntoElement {
    let active = move || look.with(|look| look.active);
    let close = move || {
        let index = index.get();
        win.act(|app, cx| app.close_tab(index, cx))
    };
    row()
        .role(AccessibilityRole::Tab)
        .label(move || look.with(|look| look.label.clone()))
        .accessibility_state(move || AccessibilityState {
            selected: active(),
            ..Default::default()
        })
        .flex_none()
        .max_w(px(260.))
        .h(px(30.))
        .gap(px(6.))
        .pl_3()
        .pr_1()
        .border_1()
        .border_b(px(0.))
        .border_color(rgba(0x00000000))
        .rounded_t(theme::RADIUS)
        .cursor_pointer()
        .text_sm()
        .text_color(move || {
            if active() {
                theme::foreground()
            } else {
                theme::muted()
            }
        })
        .hover(|s| s.bg(theme::accent()))
        .style_when(active, |s| {
            s.bg(theme::background()).border_color(theme::border())
        })
        .on_press(move || {
            let index = index.get();
            win.act(|app, cx| app.activate_tab(index, cx))
        })
        .on_aux_click(move |event: &AuxClickEvent| {
            if event.button == AuxClickButton::Middle {
                close();
            }
        })
        .child(icon(Icon::Search, 12.).tint_color(theme::muted()))
        .child(line(move || look.with(|look| look.label.clone())))
        .child(when(
            move || look.with(|look| look.searching),
            || spinner(12.),
        ))
        .child(when(
            move || look.with(|look| look.count.is_some()),
            move || {
                note(move || look.with(|look| look.count.clone().unwrap_or_default())).flex_none()
            },
        ))
        .child(view().flex_none().w(px(24.)).child(when(
            move || look.with(|look| look.closable),
            move || {
                icon_button(
                    Icon::Close,
                    Scale::Small,
                    Cmd::CloseTab.tip("Close tab"),
                    close,
                )
            },
        )))
}
