//! Inviting users of the GPUI edition to try the nsh edition, which becomes
//! the only one if testing goes well (docs/nsh-edition.md): a notification
//! once, then a note in the status bar until it is turned down. Help and the
//! command palette lead to the same dialog at any time.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app::SearchApp;
use super::windows::Windows;
use dowse::engine::update::invitation::Invitation;
use dowse::engine::update::release::Edition;

/// How to install the nsh edition or switch to it and back.
const GUIDE: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/blob/master/docs/nsh-edition.md"
);

/// What the nsh edition needs beyond what this one does.
const REQUIREMENT: Option<&str> = if cfg!(target_os = "macos") {
    Some("It needs macOS 14 or later.")
} else if cfg!(target_os = "linux") {
    Some("It needs glibc 2.39 and GTK 4.14 or later, such as in Ubuntu 24.04.")
} else {
    None
};

struct GlobalInvitation(Invitation);

impl Global for GlobalInvitation {}

pub(super) fn init(cx: &mut App) {
    let file = Windows::config(cx).nsh_invitation_file();
    let available = Edition::Nsh.build().is_some();
    cx.set_global(GlobalInvitation(Invitation::load(file, available)));
}

impl SearchApp {
    /// Announce the nsh edition in this window, unless that was done before.
    pub(super) fn announce_nsh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !cx.global_mut::<GlobalInvitation>().0.announce() {
            return;
        }
        let app = cx.entity().downgrade();
        window.push_notification(
            Notification::new()
                .icon(Lucide::FlaskConical)
                .title("Try the nsh edition of dowse")
                .message(
                    "It draws dowse with your system's own views, and becomes the only edition \
                     if testing goes well.",
                )
                .action(move |_, _, cx| {
                    let app = app.clone();
                    Button::new("nsh-learn-more")
                        .primary()
                        .label("Learn More")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.dismiss(window, cx);
                            let app = app.clone();
                            window.defer(cx, move |window, cx| {
                                app.update(cx, |app, cx| app.open_nsh_invitation(window, cx))
                                    .ok();
                            });
                        }))
                }),
            cx,
        );
    }

    /// The dialog about the nsh edition and how to try it.
    pub(super) fn open_nsh_invitation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        window.open_dialog(cx, |dialog, _, cx| {
            let muted = cx.theme().muted_foreground;
            let paragraph = |text: &'static str| div().text_sm().text_color(muted).child(text);
            let body = v_flex()
                .gap_3()
                .child(
                    div()
                        .text_lg()
                        .font_semibold()
                        .child("Try the nsh edition of dowse"),
                )
                .child(paragraph(
                    "dowse is moving from GPUI to nsh, which draws it with your system's own \
                     views. If testing goes well, nsh becomes the only edition and this one ends.",
                ))
                .child(paragraph(
                    "It does everything this edition does, and shares its repositories, settings, \
                     indexes and open windows, so you can switch back at any time.",
                ))
                .children(REQUIREMENT.map(paragraph));
            let footer = h_flex()
                .gap_2()
                .justify_end()
                .when(cx.global::<GlobalInvitation>().0.stands(), |row| {
                    row.child(
                        Button::new("nsh-decline")
                            .ghost()
                            .label("Don't Remind Me")
                            .on_click(|_, window, cx| {
                                cx.global_mut::<GlobalInvitation>().0.decline();
                                window.close_dialog(cx);
                                cx.refresh_windows();
                            }),
                    )
                })
                .child(
                    Button::new("nsh-close")
                        .ghost()
                        .label("Close")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new("nsh-guide")
                        .primary()
                        .icon(Lucide::ExternalLink)
                        .label("How to Switch")
                        .on_click(|_, window, cx| {
                            cx.open_url(GUIDE);
                            window.close_dialog(cx);
                        }),
                );
            dialog.w(px(520.)).child(body).footer(footer)
        });
    }

    /// The status bar's note of the nsh edition.
    pub(super) fn render_nsh_invitation(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        cx.global::<GlobalInvitation>().0.stands().then(|| {
            h_flex()
                .id("nsh-invitation")
                .gap_1()
                .cursor_pointer()
                .hover(|style| style.underline())
                .child(Icon::new(Lucide::FlaskConical).xsmall())
                .child("Try the nsh edition")
                .tooltip(|window, cx| {
                    Tooltip::new("The edition that may replace this one").build(window, cx)
                })
                .on_click(cx.listener(|this, _, window, cx| this.open_nsh_invitation(window, cx)))
                .into_any_element()
        })
    }
}
