//! The dialogs over a search window.

use nsh_core::prelude::*;

use super::main_menu::REPOSITORY;
use super::{Win, palette, updates};
use crate::state::app::Dialog;
use crate::system;
use crate::ui::*;

pub fn dialogs(win: Win) -> impl IntoElement {
    region(
        move || win.get(|app| app.dialog),
        move |dialog| {
            let close = move || win.act(|app, cx| app.close_dialog(cx));
            dialog.map(|dialog| match dialog {
                Dialog::About => {
                    modal("About dowse", 400., None, close, about(close)).into_element()
                }
                Dialog::Updates => modal(
                    "Updates",
                    560.,
                    None,
                    close,
                    updates::updates(close, move |error| {
                        win.act(|app, cx| app.notify_error(error, cx))
                    }),
                )
                .into_element(),
                Dialog::CommandPalette => modal(
                    "Command palette",
                    640.,
                    Some(72.),
                    close,
                    palette::palette(win),
                )
                .into_element(),
            })
        },
    )
}

fn about(close: impl Fn() + 'static) -> impl IntoElement {
    view()
        .relative()
        .items_center()
        .gap_2()
        .px_4()
        .py_6()
        .child(
            view()
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .child(icon_button(Icon::Close, Scale::Small, "Close", close)),
        )
        .child(icon(Icon::Dowse, 56.).tint_color(theme::foreground()))
        .child(
            text("dowse")
                .pt_2()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(format!("Version {}, nsh edition", dowse::app::VERSION))
                .text_sm()
                .text_color(theme::muted()),
        )
        .child(
            text(dowse::app::DESCRIPTION)
                .max_w(px(300.))
                .text_center()
                .text_sm()
                .text_color(theme::muted()),
        )
        .child(view().pt_2().child(text_button(
            Kind::Ghost,
            Scale::Small,
            Some(Icon::Github),
            "dowse on GitHub",
            || system::browse(REPOSITORY),
        )))
}
