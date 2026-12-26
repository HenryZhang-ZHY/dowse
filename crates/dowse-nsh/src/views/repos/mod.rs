//! The repositories page: the workspace's repositories, to filter, select
//! and act on several at once (pull, index, tag, sync, remove); an owner's
//! GitHub repositories, to clone; the background tasks; and settings.

mod github;
mod settings;
mod tasks;
mod workspace;

use std::rc::Rc;

use nsh_core::prelude::*;

use super::Win;
use super::commands::Cmd;
use crate::entity::look;
use crate::state::manager::Section;
use crate::state::tasks::TaskHub;
use crate::ui::*;
use dowse::engine::settings::IndexLocation;
use dowse::engine::sync::Interval;

/// Height of a table's header, which holds the bulk actions when rows are
/// selected, so choosing one moves nothing.
const HEADER_HEIGHT: f32 = 40.;
const PAGE_WIDTH: f32 = 1180.;

pub fn page(win: Win) -> impl IntoElement {
    view().flex_1().min_h_0().child(header(win)).child(
        view()
            .flex_1()
            .min_h_0()
            .w_full()
            .max_w(px(PAGE_WIDTH))
            .mx(auto())
            .child(region(
                move || win.get(|app| app.manager.section),
                move |section| match section {
                    Section::Workspace => workspace::section(win).into_element(),
                    Section::GitHub => github::section(win).into_element(),
                    Section::Tasks => tasks::section(win).into_element(),
                    Section::Settings => settings::section(win).into_element(),
                },
            )),
    )
}

fn header(win: Win) -> impl IntoElement {
    let sections = vec![
        (
            Section::Workspace,
            Some(Icon::FolderGit2),
            IntoReactive::into_reactive(move || {
                format!("Workspace · {}", win.get(|app| app.members.len()))
            }),
        ),
        (
            Section::GitHub,
            Some(Icon::Github),
            Reactive::Static("GitHub".into()),
        ),
        (
            Section::Tasks,
            Some(Icon::ListChecks),
            IntoReactive::into_reactive(|| {
                match look(|cx| TaskHub::global(cx).read(cx).active_count()) {
                    0 => "Tasks".to_string(),
                    active => format!("Tasks · {active}"),
                }
            }),
        ),
        (
            Section::Settings,
            Some(Icon::Settings),
            Reactive::Static("Settings".into()),
        ),
    ];
    let add = dropdown(
        menu_trigger(
            Kind::Primary,
            Scale::Small,
            Some(Icon::Plus),
            Some(Reactive::Static("Add".into())),
            true,
        ),
        230.,
        vec![
            entry("Add Folders…", move || {
                win.act(|app, cx| app.prompt_for_repositories(cx))
            })
            .icon(Icon::FolderOpen)
            .shortcut(Cmd::AddRepository.shortcut())
            .into_element(),
            entry("Clone from GitHub…", move || {
                win.act(|app, cx| app.show_section(Section::GitHub, cx))
            })
            .icon(Icon::Github)
            .into_element(),
        ],
    );
    view()
        .flex_none()
        .w_full()
        .border_b_1()
        .border_color(theme::border())
        .child(
            row()
                .w_full()
                .max_w(px(PAGE_WIDTH))
                .mx(auto())
                .px_6()
                .py_3()
                .gap_4()
                .child(
                    view()
                        .gap(px(2.))
                        .child(
                            text("Repositories")
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            row()
                                .gap_1()
                                .child(icon(Icon::Layers, 12.).tint_color(theme::muted()))
                                .child(note(move || win.get(|app| app.workspace_name()))),
                        ),
                )
                .child(segmented(
                    sections,
                    move || win.get(|app| app.manager.section),
                    move |section| win.act(|app, cx| app.show_section(section, cx)),
                ))
                .child(view().flex_1())
                .child(add),
        )
}

/// How many of the rows shown are selected, as a header's box shows it.
fn chosen(selected: usize, shown: usize) -> Tick {
    match selected {
        0 => Tick::Off,
        n if n >= shown => Tick::On,
        _ => Tick::Some,
    }
}

fn location_label(location: IndexLocation) -> &'static str {
    match location {
        IndexLocation::Repo => "In the repository (.tgrep)",
        IndexLocation::External => "Outside the repository",
    }
}

/// Menu rows for the index locations, calling `choose` with the one picked:
/// `None` for the app's default. `current` ticks the choice in use, when
/// there is one to show.
fn location_entries(
    win: Win,
    current: Option<Rc<dyn Fn() -> Option<IndexLocation>>>,
    choose: impl Fn(Option<IndexLocation>) + 'static,
) -> Vec<AnyElement> {
    let default = move || win.look(|app, cx| app.hub.read(cx).index_settings().location());
    let choices = [
        None,
        Some(IndexLocation::Repo),
        Some(IndexLocation::External),
    ];
    let choose = Rc::new(choose);
    let mut entries: Vec<AnyElement> = choices
        .into_iter()
        .map(|location| {
            let choose = choose.clone();
            let label = IntoReactive::into_reactive(move || match location {
                Some(location) => location_label(location).to_string(),
                None => format!("Default: {}", location_label(default())),
            });
            ticked(
                entry(label, move || choose(location)),
                current.clone(),
                location,
            )
        })
        .collect();
    entries.insert(1, separator());
    entries
}

/// Menu rows for the pull intervals, calling `choose` with the one picked.
/// `current` ticks the interval in use, when there is one to show.
fn interval_entries(
    current: Option<Rc<dyn Fn() -> Option<Interval>>>,
    choose: impl Fn(Option<Interval>) + 'static,
) -> Vec<AnyElement> {
    let presets = Interval::PRESETS
        .iter()
        .map(|preset| preset.parse::<Interval>().expect("presets parse"));
    let choose = Rc::new(choose);
    let mut entries: Vec<AnyElement> = std::iter::once(None)
        .chain(presets.map(Some))
        .map(|every| {
            let choose = choose.clone();
            let label = match every {
                Some(every) => format!("Every {every}"),
                None => "Never".to_string(),
            };
            ticked(entry(label, move || choose(every)), current.clone(), every)
        })
        .collect();
    entries.insert(1, separator());
    entries
}

fn ticked<T: Copy + PartialEq + 'static>(
    entry: Entry,
    current: Option<Rc<dyn Fn() -> T>>,
    choice: T,
) -> AnyElement {
    match current {
        Some(current) => entry.checked(move || current() == choice).into_element(),
        None => entry.into_element(),
    }
}

/// A bordered block of the page with room for a title and what it does.
fn panel() -> View {
    row()
        .flex_none()
        .mx_6()
        .gap_4()
        .p_3()
        .border_1()
        .border_color(theme::border())
        .rounded(theme::RADIUS_LARGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_box_tells_none_some_and_all_apart() {
        assert_eq!(chosen(0, 0), Tick::Off);
        assert_eq!(chosen(0, 3), Tick::Off);
        assert_eq!(chosen(2, 3), Tick::Some);
        assert_eq!(chosen(3, 3), Tick::On);
    }
}
