//! What a window shows before there is anything to search, and before
//! anything is searched for.

use std::path::PathBuf;

use nsh_core::prelude::*;

use super::Win;
use super::commands::Cmd;
use super::main_menu::{recent, short_dir};
use crate::entity::act;
use crate::state::manager::Section;
use crate::state::windows::Windows;
use crate::ui::*;
use dowse::app::format;
use dowse::engine::workspace;

pub fn page(win: Win) -> impl IntoElement {
    scrolling(
        view()
            .min_h(relative(1.))
            .items_center()
            .justify_center()
            .gap_4()
            .px_6()
            .py_12()
            .child(icon(Icon::Dowse, 48.).tint_color(theme::foreground()))
            .child(
                text("Search across your repositories")
                    .text_2xl()
                    .text_center()
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                text("Add the repositories you work with. Each gets a trigram index, in its .tgrep directory to share with the tgrep command-line tool, or outside it if you clean your working copies. Tag them, e.g. mirror, dev or owner:alice, to choose which ones a search covers.")
                    .max_w(px(560.))
                    .text_center()
                    .text_color(theme::muted()),
            )
            .child(
                row()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .child(text_button(
                        Kind::Primary,
                        Scale::Medium,
                        Some(Icon::Plus),
                        "Add Repositories…",
                        move || win.act(|app, cx| app.prompt_for_repositories(cx)),
                    ))
                    .child(text_button(
                        Kind::Outline,
                        Scale::Medium,
                        Some(Icon::Github),
                        "Clone from GitHub…",
                        move || win.act(|app, cx| app.open_section(Section::GitHub, cx)),
                    ))
                    .child(text_button(
                        Kind::Outline,
                        Scale::Medium,
                        Some(Icon::FolderOpen),
                        "Open Workspace…",
                        move || win.act(|app, cx| app.prompt_open_workspace(cx)),
                    )),
            )
            .child(
                text("Choosing a folder that holds several git repositories adds each of them.")
                    .text_sm()
                    .text_center()
                    .text_color(theme::muted()),
            )
            .child(when(
                move || !recent(win).is_empty(),
                move || recents(win),
            )),
    )
}

fn recents(win: Win) -> impl IntoElement {
    view()
        .pt_4()
        .gap_1()
        .items_center()
        .child(
            text("Recent workspaces")
                .text_sm()
                .text_color(theme::muted()),
        )
        .child(each(
            move || recent(win).into_iter().take(5).collect::<Vec<_>>(),
            |file: &PathBuf| file.clone(),
            move |file, _| {
                let file = file.get_untracked();
                let (opened, forgotten) = (file.clone(), file.clone());
                row()
                    .gap_2()
                    .child(
                        link_button(workspace::name(&file), move || {
                            let file = opened.clone();
                            win.act(|app, cx| app.open_workspace_file(file, cx))
                        })
                        .text_sm(),
                    )
                    .child(note(short_dir(&file)))
                    .child(icon_button(
                        Icon::Close,
                        Scale::Small,
                        "Remove from recent workspaces",
                        move || act(|cx| Windows::forget_recent(&forgotten, cx)),
                    ))
            },
        ))
}

/// How to search, while a tab has no query.
pub fn tips(win: Win) -> impl IntoElement {
    let keys = |cmds: &[Cmd]| {
        cmds.iter()
            .filter_map(|cmd| cmd.shortcut())
            .collect::<Vec<_>>()
            .join("  ")
    };
    let click = if cfg!(target_os = "macos") {
        "⌘Click"
    } else {
        "Ctrl+Click"
    };
    let tips: Vec<(String, &'static str)> = vec![
        ("parse config".into(), "Files containing both, on any lines"),
        ("a OR b  NOT c".into(), "Either term; files without c"),
        (
            "\"a b\"  /a\\d+/".into(),
            "Exact phrase; regular expression",
        ),
        (
            "lang:rust  -path:test".into(),
            "Qualifiers: path, lang, repo, branch, tag",
        ),
        (
            keys(&[Cmd::ToggleCaseSensitive, Cmd::ToggleWholeWord]),
            "Match case, whole word",
        ),
        (
            format!("{}  .*", keys(&[Cmd::ToggleRegex])),
            "Whole query as one regular expression",
        ),
        (
            "path:src/*.rs".into(),
            "Only matching paths; -path: drops them",
        ),
        (
            keys(&[Cmd::FocusPathFilter]),
            "A path filter box: src  *.rs  !tests",
        ),
        ("Narrow by tag".into(), "Pick which repositories to search"),
        (
            keys(&[Cmd::NewTab, Cmd::NextTab]),
            "New search tab, next tab",
        ),
        ("Click a line".into(), "Preview the file there"),
        (
            keys(&[Cmd::NextMatch, Cmd::PreviousMatch]),
            "Next and previous match",
        ),
        (click.into(), "Open in your editor directly"),
    ];
    let rows = tips.into_iter().map(|(key, what)| {
        // Each shortcut keeps its line; its description wraps below it when
        // the sidebar and the preview leave the results little room.
        view()
            .flex_row()
            .flex_wrap()
            .gap_x(px(12.))
            .child(
                text(key)
                    .w(px(190.))
                    .flex_none()
                    .number_of_lines(1)
                    .font_family(theme::MONO)
                    .text_size(theme::MONO_SIZE),
            )
            .child(
                text(what)
                    .flex_grow(1.)
                    .basis(px(220.))
                    .min_w_0()
                    .text_sm()
                    .text_color(theme::muted()),
            )
    });
    let title = move || {
        win.look(|app, cx| {
            let repos = app.repo_views(cx);
            format!(
                "Search {}",
                format::plural(app.in_scope(&repos).count(), "repository", "repositories")
            )
        })
    };
    // Scrolls when narrow results make the tips taller than the window.
    scrolling(
        view()
            .min_h(relative(1.))
            .items_center()
            .justify_center()
            .gap_4()
            .p_6()
            .child(icon(Icon::Dowse, 28.).tint_color(theme::muted()))
            .child(
                text(title)
                    .text_lg()
                    .text_center()
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                view()
                    .w_full()
                    .max_w(px(560.))
                    .gap(px(6.))
                    .children(rows.collect::<Vec<_>>()),
            ),
    )
}
