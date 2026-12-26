//! What applies to every repository rather than one: where indexes are
//! kept, and Explorer's menu.

use std::rc::Rc;

use nsh_core::prelude::*;

use super::{location_label, panel};
use crate::ui::*;
use crate::views::Win;
use dowse::engine::index::display_path;
use dowse::engine::settings::{IndexLocation, IndexSettings};

pub fn section(win: Win) -> impl IntoElement {
    let content = view().pt_4().pb_6().gap_4().child(indexes(win));
    #[cfg(windows)]
    let content = content.child(region(
        move || win.get(|app| app.manager.explorer_state()),
        move |state| state.map(|(exe, state)| explorer(win, exe, state)),
    ));
    scrolling(content)
}

fn described(title: &'static str) -> View {
    view()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(text(title).text_sm().font_weight(FontWeight::SEMIBOLD))
}

/// Where indexes are kept unless a repository says otherwise, and the
/// folder those kept outside go under.
fn indexes(win: Win) -> impl IntoElement {
    let settings =
        move || -> IndexSettings { win.look(|app, cx| app.hub.read(cx).index_settings().clone()) };
    let choices = [IndexLocation::Repo, IndexLocation::External]
        .into_iter()
        .map(|choice| {
            entry(location_label(choice), move || {
                let mut settings = untracked(settings);
                settings.location = match choice {
                    IndexLocation::Repo => None,
                    IndexLocation::External => Some(choice),
                };
                win.act(|app, cx| app.set_index_settings(settings, cx));
            })
            .checked(move || settings().location() == choice)
            .into_element()
        })
        .collect();
    panel()
        .child(icon(Icon::HardDrive, 16.).tint_color(theme::muted()))
        .child(
            described("Indexes")
                .child(note("Where repositories keep their indexes unless they say otherwise: in the repository's .tgrep, shared with the tgrep command line, or outside it, where cleaning ignored files cannot delete them. Indexes that change place are moved."))
                .child(
                    note(move || {
                        format!(
                            "Outside the repository means under {}",
                            display_path(&settings().external_dir())
                        )
                    })
                    .number_of_lines(1),
                ),
        )
        .child(dropdown(
            menu_trigger(
                Kind::Outline,
                Scale::Small,
                None,
                Some(IntoReactive::into_reactive(move || location_label(settings().location()))),
                true,
            ),
            220.,
            choices,
        ))
        .child(
            text_button(
                Kind::Ghost,
                Scale::Small,
                Some(Icon::FolderOpen),
                "Change Folder…",
                move || win.act(|app, cx| app.browse_external_index_dir(cx)),
            )
            .tooltip(tip(
                "Choose the folder indexes kept outside repositories go under",
            )),
        )
}

/// Offer "Add to dowse" in Explorer's folder menu, and opening workspace
/// files with a double click.
#[cfg(windows)]
fn explorer(
    win: Win,
    exe: std::path::PathBuf,
    state: dowse::app::shell::State,
) -> impl IntoElement {
    use dowse::app::shell::{self, State};
    let (label, detail) = match state {
        State::Missing => (
            "Add to Explorer",
            "Right-click a folder in Explorer and choose \"Add to dowse\" to add it to the last focused window, as dowse --add does. Workspace files open with a double click.",
        ),
        State::Installed => (
            "Remove from Explorer",
            "Explorer offers \"Add to dowse\" on folders, and opens workspace files with a double click.",
        ),
        State::Elsewhere => (
            "Point Explorer here",
            "Explorer's \"Add to dowse\" starts another copy of dowse.",
        ),
    };
    let exe = Rc::new(exe);
    panel()
        .child(icon(Icon::MousePointerClick, 16.).tint_color(theme::muted()))
        .child(described("Explorer").child(note(detail)))
        .child(text_button(
            Kind::Outline,
            Scale::Small,
            None,
            label,
            move || {
                let result = match state {
                    State::Installed => shell::uninstall(),
                    State::Missing | State::Elsewhere => shell::install(&exe),
                };
                win.act(|app, cx| {
                    app.manager.forget_explorer_state();
                    if let Err(error) = result {
                        app.notify_error(format!("Could not change Explorer's menu: {error}"), cx);
                    }
                    cx.notify();
                });
            },
        ))
}
