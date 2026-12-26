//! A search window: its frame, its keys, and what lies over its pages.

use std::path::PathBuf;

use nsh_base::theme as base_theme;
use nsh_core::PointerEvents;
use nsh_core::access::file_url_path;
use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes, WindowPosition};
use nsh_core::element::desktop::{WindowRef, current_window, displays, open_window, window};
use nsh_core::prelude::*;

use super::{
    Win, commands, dialogs, header, preview, repos, results, scope, sidebar, status, tabs, welcome,
};
use crate::entity::{Entity, act};
use crate::state::app::{Page, SearchApp};
use crate::state::toasts::Toast;
use crate::state::windows::Windows;
use crate::ui::*;

/// The header, which is also the window's title bar.
pub const TITLE_BAR_HEIGHT: Points = Points(46.);
const SIZE: (f32, f32) = (1280., 820.);
const MIN_SIZE: (f32, f32) = (720., 480.);
/// How far each further window is from the one before it.
const CASCADE: f32 = 28.;

/// A title bar of the window's own, over which the system draws its buttons.
pub fn attributes(min_size: (f32, f32)) -> WindowAttributes {
    let mut title_bar = TitleBarOptions::default();
    title_bar.style = TitleBarStyle::Hidden;
    title_bar.height = Some(TITLE_BAR_HEIGHT);
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(title_bar);
    attributes.min_size = Some(Some(size(px(min_size.0), px(min_size.1))));
    attributes
}

/// Where the window opened after `count` others goes: beside them.
fn position(count: usize) -> WindowPosition {
    let Some(display) = displays().into_iter().find(|display| display.primary) else {
        return WindowPosition::Center;
    };
    let area = display.visible_bounds;
    let step = CASCADE * (count % 8) as f32;
    let centered = |origin: Points, room: Points, wanted: f32| {
        origin.0 + ((room.0 - wanted) / 2.).max(0.) + step
    };
    WindowPosition::At(Point {
        x: px(centered(area.origin.x, area.size.width, SIZE.0)),
        y: px(centered(area.origin.y, area.size.height, SIZE.1)),
    })
}

/// Open a window on `app`, given how many are open already.
pub fn open(app: &Entity<SearchApp>, count: usize) -> Option<WindowRef> {
    let id = app.get(|app| app.id);
    let mut frame = attributes(MIN_SIZE);
    frame.close_on_press = Some(false);
    let (titled, closing, shown) = (app.clone(), app.clone(), app.clone());
    open_window(
        window()
            .id(format!("search-{id}"))
            .title(move || titled.get(SearchApp::title))
            .default_size(size(px(SIZE.0), px(SIZE.1)))
            .default_position(position(count))
            .attributes(frame)
            .on_close_press(move |_| {
                closing.act(|app, cx| {
                    if app.should_close(cx) {
                        app.close_window(cx);
                    }
                })
            })
            .on_open_change(move |change| {
                if !change.open {
                    act(|cx| Windows::closed(id, cx));
                }
            })
            .content(move || content(shown.clone())),
    )
}

/// Which of the pages fills the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    Welcome,
    Search,
    Repositories,
}

pub fn content(app: Entity<SearchApp>) -> impl IntoElement {
    let win = Win::new(app);
    commands::bind_keys(win);
    current_window().on_focus_change(move |focused| {
        if focused {
            win.act(|app, cx| app.activated(cx));
        }
    });
    let dropping = signal(false);
    let body = region(
        move || {
            win.get(|app| match app.page {
                Page::Repositories => Body::Repositories,
                Page::Search if app.members.is_empty() => Body::Welcome,
                Page::Search => Body::Search,
            })
        },
        move |body| match body {
            Body::Welcome => welcome::page(win).into_element(),
            Body::Search => search_page(win).into_element(),
            Body::Repositories => repos::page(win).into_element(),
        },
    );
    view()
        .relative()
        .size_full()
        .bg(theme::background())
        .text_color(theme::foreground())
        // A mouse's back and forward buttons.
        .on_aux_click(move |event: &AuxClickEvent| match event.button {
            AuxClickButton::Back => win.act(|app, cx| app.go_back(cx)),
            AuxClickButton::Forward => win.act(|app, cx| app.go_forward(cx)),
            _ => {}
        })
        .on_file_drag_enter(move |_: &FileDragEvent| dropping.set(true))
        .on_file_drag_leave(move || dropping.set(false))
        .on_file_drop(move |event: &FileDropEvent| {
            dropping.set(false);
            let paths: Vec<PathBuf> = event
                .uris
                .iter()
                .filter_map(|uri| file_url_path(uri))
                .collect();
            win.act(|app, cx| app.drop_paths(&paths, cx));
        })
        .child(header::header(win))
        .child(body)
        .child(status::bar(win))
        .child(when(move || dropping.get(), drop_hint))
        .child(dialogs::dialogs(win))
        .child(toasts(win.get(|app| app.toasts.clone())))
}

/// Says that the window takes what is dragged over it.
fn drop_hint() -> impl IntoElement {
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::None)
        .items_center()
        .justify_center()
        .border_2()
        .border_color(theme::ring())
        .bg(move || base_theme().background.opacity(0.75))
        .child(
            text("Drop folders to add them, or a workspace file to open it")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
}

fn search_page(win: Win) -> impl IntoElement {
    view()
        .flex_1()
        .min_h_0()
        .child(tabs::strip(win))
        .child(scope::bar(win))
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_h_0()
                .child(when(
                    move || win.get(|app| app.sidebar_open),
                    move || sidebar::sidebar(win),
                ))
                .child(preview::beside(win, results::results(win))),
        )
}

/// The messages over the window's lower right corner.
pub fn toasts(toasts: Entity<crate::state::toasts::Toasts>) -> impl IntoElement {
    let shown = toasts.clone();
    view()
        .absolute()
        .right(px(16.))
        .bottom(px(40.))
        .gap_2()
        .items_end()
        .child(each(
            move || shown.get(|toasts| toasts.shown().to_vec()),
            |toast: &Toast| toast.id,
            move |toast, _| {
                let toasts = toasts.clone();
                let Toast {
                    id,
                    error,
                    text: message,
                } = toast.get_untracked();
                let (glyph, color) = if error {
                    (Icon::TriangleAlert, theme::danger())
                } else {
                    (Icon::Info, theme::info())
                };
                row()
                    .role(AccessibilityRole::Alert)
                    .label(message.clone())
                    .items_start()
                    .gap_2()
                    .w(px(380.))
                    .pl_3()
                    .pr_1()
                    .py_2()
                    .rounded(theme::RADIUS_LARGE)
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::popover())
                    .shadow_lg()
                    .child(icon(glyph, 16.).mt(px(4.)).tint_color(color))
                    .child(
                        text(message)
                            .flex_1()
                            .min_w_0()
                            .py(px(2.))
                            .text_sm()
                            .selectable(true),
                    )
                    .child(icon_button(
                        Icon::Close,
                        Scale::Small,
                        "Dismiss",
                        move || toasts.act(|toasts, cx| toasts.dismiss(id, cx)),
                    ))
            },
        ))
}
