//! The window's title bar: the menu, back and forward, the search box with
//! its options, and the tools beside the window's own buttons.

use nsh_base::title_bar;
use nsh_core::prelude::*;

use super::commands::Cmd;
use super::window::TITLE_BAR_HEIGHT;
use super::{Win, main_menu};
use crate::state::app::{Page, SearchApp};
use crate::ui::*;

/// Empty title bar kept beside the search box for dragging the window.
const DRAG_GAP: f32 = 40.;

/// The search page with results to show: where the sidebar and the preview
/// pane are.
fn has_results_page(app: &SearchApp) -> bool {
    app.page == Page::Search && !app.members.is_empty()
}

pub fn header(win: Win) -> impl IntoElement {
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
                .gap_3()
                .px_3()
                .child(navigation(win))
                .child(view().flex_1().max_w(px(960.)).child(search_box(win)))
                .child(when(
                    move || win.get(SearchApp::path_filter_shown),
                    move || view().w(px(280.)).flex_none().child(path_box(win)),
                ))
                // Somewhere to take hold of the window, however narrow.
                .child(view().flex_none().w(px(DRAG_GAP)))
                .child(
                    row()
                        .flex_none()
                        .ml(auto())
                        .gap_1()
                        .child(preview_button(win))
                        .child(main_menu::more_menu(win)),
                ),
        )
}

fn navigation(win: Win) -> impl IntoElement {
    let sidebar = pane_button(
        win,
        Icon::PanelLeft,
        |app| app.sidebar_open,
        ("Hide the filters", "Show the filters"),
        Cmd::ToggleSidebar,
    );
    row()
        .flex_none()
        .gap(px(2.))
        .child(main_menu::main_menu(win))
        .child(sidebar)
        .child(
            icon_button(
                Icon::ArrowLeft,
                Scale::Small,
                move || win.get(|app| app.back_tooltip()),
                move || win.act(|app, cx| app.go_back(cx)),
            )
            .disabled(move || !win.get(SearchApp::can_go_back)),
        )
        .child(
            icon_button(
                Icon::ArrowRight,
                Scale::Small,
                move || win.get(|app| app.forward_tooltip()),
                move || win.act(|app, cx| app.go_forward(cx)),
            )
            .disabled(move || !win.get(SearchApp::can_go_forward)),
        )
}

fn preview_button(win: Win) -> impl IntoElement {
    pane_button(
        win,
        Icon::PanelRight,
        |app| app.tab().preview_open,
        ("Hide the preview", "Show the preview"),
        Cmd::TogglePreview,
    )
}

/// Shows and hides a pane of the results page.
fn pane_button(
    win: Win,
    glyph: Icon,
    open: fn(&SearchApp) -> bool,
    (hide, show): (&'static str, &'static str),
    cmd: Cmd,
) -> impl IntoElement {
    icon_button(
        glyph,
        Scale::Small,
        move || cmd.tip(if win.get(open) { hide } else { show }),
        move || win.act(|app, cx| cmd.run(app, cx)),
    )
    .selected(move || win.get(|app| has_results_page(app) && open(app)))
    .style_when(
        move || win.get(|app| has_results_page(app) && open(app)),
        |s| s.bg(theme::accent()),
    )
    .disabled(move || !win.get(has_results_page))
}

/// The active tab's query. Each tab has a box of its own, so what is
/// selected in one stays out of the others.
fn search_box(win: Win) -> impl IntoElement {
    region(
        move || win.get(|app| app.tab().search_input.clone()),
        move |input| {
            field(
                &input,
                "Search code…  e.g. parse config lang:rust -path:tests",
            )
            .size(Scale::Medium)
            .icon(Icon::Search)
            .clearable()
            .disabled(move || win.get(|app| app.members.is_empty()))
            .on_change(move || win.act(|app, cx| app.query_typed(cx)))
            .on_submit(move || win.act(|app, cx| app.query_submitted(cx)))
            .suffix(options(win))
        },
    )
}

fn path_box(win: Win) -> impl IntoElement {
    region(
        move || win.get(|app| app.tab().path_input.clone()),
        move |input| {
            field(&input, "Filter paths: src *.rs !test")
                .size(Scale::Medium)
                .icon(Icon::Funnel)
                .clearable()
                .disabled(move || win.get(|app| app.members.is_empty()))
                .on_change(move || win.act(|app, cx| app.query_typed(cx)))
                .on_submit(move || win.act(|app, cx| app.query_submitted(cx)))
        },
    )
}

/// How the query is matched, inside the search box.
fn options(win: Win) -> impl IntoElement {
    let option = move |glyph, tip: String, on: fn(&SearchApp) -> bool, cmd: Cmd| {
        toggle_button(
            glyph,
            Scale::Small,
            tip,
            move || win.get(on),
            move || win.act(|app, cx| cmd.run(app, cx)),
        )
    };
    let regex = Cmd::ToggleRegex.tip("Whole query is one regular expression");
    row()
        .flex_none()
        .gap(px(2.))
        .child(option(
            Icon::CaseSensitive,
            Cmd::ToggleCaseSensitive.tip("Match case"),
            |app| app.tab().case_sensitive,
            Cmd::ToggleCaseSensitive,
        ))
        .child(option(
            Icon::WholeWord,
            Cmd::ToggleWholeWord.tip("Match whole word"),
            |app| app.tab().whole_word,
            Cmd::ToggleWholeWord,
        ))
        .child(option(
            Icon::Regex,
            format!("{regex}; use /…/ for a regex term"),
            |app| app.tab().regex,
            Cmd::ToggleRegex,
        ))
        .child(toggle_button(
            Icon::Funnel,
            Scale::Small,
            format!(
                "{}; path: in the query does the same",
                Cmd::FocusPathFilter.tip("Filter paths")
            ),
            move || win.get(SearchApp::path_filter_shown),
            move || win.act(|app, cx| app.toggle_path_filter(cx)),
        ))
}
