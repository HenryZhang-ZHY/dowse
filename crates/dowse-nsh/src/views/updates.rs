//! The dialog about updates: the newer release and its notes, installing it
//! and restarting, or that dowse is up to date.

use std::time::SystemTime;

use nsh_base::{TextViewLinks, text_view};
use nsh_core::prelude::*;

use crate::entity::{Context, act, look};
use crate::state::updates::{Install, UpdateHub, automatic_note};
use crate::system;
use crate::ui::*;
use dowse::app::format;
use dowse::engine::update::install::Progress;

/// How things stand, without how far an install is.
#[derive(Clone, PartialEq)]
enum Standing {
    Checking,
    CheckFailed(String),
    UpToDate {
        checked: Option<SystemTime>,
    },
    Available {
        version: String,
        notes: String,
        page: String,
        skipped: bool,
        /// Why this copy of dowse cannot replace itself.
        cannot_install: Option<String>,
        failed: Option<String>,
    },
    Installing {
        version: String,
    },
    Installed {
        version: String,
        restarting: bool,
    },
}

fn standing() -> Standing {
    look(|cx| {
        let hub = UpdateHub::global(cx);
        let hub = hub.read(cx);
        let Some(release) = hub.newer() else {
            return if hub.checking() {
                Standing::Checking
            } else if let Some(error) = hub.check_error() {
                Standing::CheckFailed(error.to_string())
            } else {
                Standing::UpToDate {
                    checked: hub.checked_at(),
                }
            };
        };
        match hub.install_state() {
            Install::Done(version) => Standing::Installed {
                version: version.to_string(),
                restarting: hub.restarting(),
            },
            Install::Running(_) => Standing::Installing {
                version: release.version.to_string(),
            },
            state => Standing::Available {
                version: release.version.to_string(),
                notes: release.notes.clone(),
                page: release.page.clone(),
                skipped: hub.offer().is_none(),
                cannot_install: hub.cannot_install().map(str::to_string),
                failed: match state {
                    Install::Failed(error) => Some(error.clone()),
                    _ => None,
                },
            },
        }
    })
}

fn change<R>(f: impl FnOnce(&mut UpdateHub, &mut Context<UpdateHub>) -> R) -> R {
    act(|cx| UpdateHub::global(cx).update(cx, f))
}

fn heading(words: String) -> Text {
    text(words).text_lg().font_weight(FontWeight::SEMIBOLD)
}

fn detail(words: impl IntoReactive<SharedString>) -> Text {
    text(words).text_sm().text_color(theme::muted())
}

pub fn updates(
    close: impl Fn() + Clone + 'static,
    report: impl Fn(String) + Clone + 'static,
) -> impl IntoElement {
    region(standing, move |standing| {
        let (body, buttons) = draw(standing, close.clone(), report.clone());
        view()
            .gap_4()
            .p_5()
            .child(body.gap_3())
            .child(row().flex_wrap().justify_end().gap_2().children(buttons))
    })
}

fn draw(
    standing: Standing,
    close: impl Fn() + Clone + 'static,
    report: impl Fn(String) + 'static,
) -> (View, Vec<AnyElement>) {
    let current = look(|cx| UpdateHub::global(cx).read(cx).current().to_string());
    let ghost = |glyph, label: &'static str, run: Box<dyn Fn()>| {
        text_button(Kind::Ghost, Scale::Medium, glyph, label, run).into_element()
    };
    let closing = |label| ghost(None, label, Box::new(close.clone()));
    let again = || {
        ghost(
            Some(Icon::RefreshCw),
            "Check Again",
            Box::new(|| change(|hub, cx| hub.check(cx))),
        )
    };
    let automatic = || note(look(automatic_note));
    match standing {
        Standing::Checking => (
            view()
                .child(
                    row()
                        .gap_2()
                        .child(spinner(16.))
                        .child(heading("Looking for updates…".into())),
                )
                .child(automatic()),
            vec![closing("Close")],
        ),
        Standing::CheckFailed(error) => (
            view()
                .child(heading("Could not look for updates".into()))
                .child(detail(error))
                .child(automatic()),
            vec![again(), closing("Close")],
        ),
        Standing::UpToDate { checked } => (
            view()
                .child(heading(format!("dowse {current} is up to date")))
                .children(checked.map(|at| {
                    detail(format!("Checked {}.", format::ago(at, SystemTime::now())))
                }))
                .child(automatic()),
            vec![again(), closing("Close")],
        ),
        Standing::Installing { version } => (
            view()
                .child(heading(format!("Updating to dowse {version}")))
                .child(meter("Update", || progress().0))
                .child(detail(|| progress().1).tabular_nums()),
            vec![ghost(
                None,
                "Cancel",
                Box::new(|| change(|hub, _| hub.cancel_install())),
            )],
        ),
        Standing::Installed {
            version,
            restarting,
        } => (
            view()
                .child(heading(format!("dowse {version} is installed")))
                .child(detail(format!(
                    "Restart dowse to run it. Your windows and searches come back. Until then dowse {current} keeps running."
                ))),
            vec![
                closing("Later"),
                text_button(
                    Kind::Primary,
                    Scale::Medium,
                    Some(Icon::RotateCw),
                    if restarting {
                        "Restarting…"
                    } else {
                        "Restart Now"
                    },
                    move || {
                        if let Err(error) = change(|hub, cx| hub.restart(cx)) {
                            report(error);
                        }
                    },
                )
                .disabled(restarting)
                .into_element(),
            ],
        ),
        Standing::Available {
            version,
            notes,
            page,
            skipped,
            cannot_install,
            failed,
        } => {
            let again = failed.is_some();
            let mut body = view()
                .child(heading(format!("dowse {version} is available")))
                .child(detail(format!("You have {current}.")));
            if !notes.trim().is_empty() {
                body = body.child(release_notes(notes));
            }
            if let Some(error) = failed {
                body = body.child(
                    text(format!("The update failed: {error}"))
                        .text_sm()
                        .text_color(theme::danger()),
                );
            }
            let mut buttons = vec![ghost(
                Some(Icon::Github),
                "Release Page",
                Box::new(move || system::browse(page.clone())),
            )];
            if !skipped {
                let close = close.clone();
                buttons.push(ghost(
                    None,
                    "Skip This Version",
                    Box::new(move || {
                        change(|hub, cx| hub.skip(cx));
                        close();
                    }),
                ));
            }
            buttons.push(closing("Close"));
            match cannot_install {
                Some(reason) => {
                    body = body.child(detail(format!(
                        "dowse cannot install it here: {reason}. Download it from the release page."
                    )));
                }
                None => buttons.push(
                    text_button(
                        Kind::Primary,
                        Scale::Medium,
                        Some(Icon::Download),
                        if again { "Try Again" } else { "Install" },
                        || change(|hub, cx| hub.install(cx)),
                    )
                    .into_element(),
                ),
            }
            (body, buttons)
        }
    }
}

fn release_notes(notes: String) -> impl IntoElement {
    view()
        .rounded(theme::RADIUS)
        .border_1()
        .border_color(theme::border())
        .child(
            scroll().max_h(px(280.)).child(
                view().p_3().child(
                    text_view()
                        .markdown(SharedString::from(notes))
                        .selectable(true)
                        .links(TextViewLinks::Open)
                        .gap_3(),
                ),
            ),
        )
}

/// How far the install is, of 1 when that is known, and in words.
fn progress() -> (Option<f32>, String) {
    look(|cx| {
        let hub = UpdateHub::global(cx);
        let hub = hub.read(cx);
        let Install::Running(progress) = hub.install_state() else {
            return (Some(1.), String::new());
        };
        match progress {
            Progress::Downloading {
                done,
                total: Some(total),
            } if *total > 0 => (
                Some(*done as f32 / *total as f32),
                format!(
                    "Downloading… {} of {}",
                    format::kilobytes(done / 1024),
                    format::kilobytes(total / 1024)
                ),
            ),
            Progress::Downloading { done, .. } => (
                None,
                format!("Downloading… {}", format::kilobytes(done / 1024)),
            ),
            Progress::Unpacking => (Some(1.), "Unpacking…".into()),
            Progress::Installing => (Some(1.), "Installing…".into()),
        }
    })
}
