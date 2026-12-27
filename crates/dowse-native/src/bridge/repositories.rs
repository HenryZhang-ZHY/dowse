//! The workspace's repositories, and the settings that apply to all.

use std::time::SystemTime;

use nsh_core::prelude::*;

use super::search::tag_label;
use super::{ask, view};
use crate::components::ui::Tick;
use crate::entity::App;
use crate::state::app::SearchApp;
use crate::state::hub::{IndexActivity, IndexJob, RepoView};
use crate::state::manager::Section;
use crate::state::tasks::TaskHub;
use crate::system;
use dowse_core::app::format;
use dowse_core::engine::index::display_path;
use dowse_core::engine::settings::IndexLocation;
use dowse_core::engine::sync::Interval;

/// The repositories page of a window.
#[module]
pub struct Repositories;

/// Where indexes are kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum Location {
    /// In the repository's `.tgrep`.
    #[default]
    Inside,
    Outside,
}

impl From<IndexLocation> for Location {
    fn from(location: IndexLocation) -> Self {
        match location {
            IndexLocation::Repo => Self::Inside,
            IndexLocation::External => Self::Outside,
        }
    }
}

impl From<Location> for IndexLocation {
    fn from(location: Location) -> Self {
        match location {
            Location::Inside => Self::Repo,
            Location::Outside => Self::External,
        }
    }
}

/// The page's own header.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct PageLook {
    pub section: Section,
    pub workspace: String,
    pub repositories: u32,
    /// Tasks running or waiting.
    pub tasks: u32,
}

/// What the last pull of a repository said.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct PullNote {
    pub ok: bool,
    pub text: String,
}

/// A repository of the workspace.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct RepositoryLook {
    /// Its folder.
    pub id: String,
    pub name: String,
    pub branch: Option<String>,
    pub tags: Vec<String>,
    /// How often it is pulled: `1h`.
    pub pull_every: Option<String>,
    pub git: bool,
    /// Where its index stands.
    pub index: String,
    pub busy: bool,
    pub problem: bool,
    /// Its folder is gone.
    pub missing: bool,
    pub pulling: bool,
    pub pull: Option<PullNote>,
    pub selected: bool,
    pub expanded: bool,
    /// Its own choice, when it does not follow the app's.
    pub location: Option<Location>,
    pub index_folder: Option<String>,
    pub warning: Option<String>,
}

/// The repositories the filter keeps.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct RepositoriesLook {
    /// The workspace has repositories, shown or not.
    pub any: bool,
    /// `3 repositories`, or `1 of 3 shown`.
    pub count: String,
    pub rows: Vec<RepositoryLook>,
    /// Repositories selected, shown or not.
    pub selected: u32,
    /// How many of those shown are.
    pub tick: Tick,
    /// Where indexes are kept unless a repository says otherwise.
    pub location: Location,
}

/// How dowse stands in Explorer's menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PropEnum)]
pub enum ExplorerLook {
    Missing,
    Installed,
    /// The menus start another copy of dowse.
    Elsewhere,
}

/// What applies to every repository.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct SettingsLook {
    pub location: Location,
    /// The folder indexes kept outside their repositories go under.
    pub folder: String,
    /// Only where there is an Explorer.
    pub explorer: Option<ExplorerLook>,
}

#[module]
impl Repositories {
    /// The page's own header.
    pub fn page(window: u32, _cx: &mut ModuleCx) -> Memo<PageLook> {
        view(window, |app, cx| PageLook {
            section: app.manager.section,
            workspace: app.workspace_name(),
            repositories: app.members.len() as u32,
            tasks: TaskHub::global(cx).read(cx).active_count() as u32,
        })
    }

    /// The repositories the filter keeps.
    pub fn list(window: u32, _cx: &mut ModuleCx) -> Memo<RepositoriesLook> {
        view(window, list)
    }

    /// What applies to every repository.
    pub fn settings(window: u32, _cx: &mut ModuleCx) -> Memo<SettingsLook> {
        view(window, settings)
    }

    /// The intervals a repository can be pulled at.
    pub fn intervals() -> Vec<String> {
        let presets = Interval::PRESETS.iter();
        presets
            .map(|preset| {
                let interval: Interval = preset.parse().expect("presets parse");
                interval.to_string()
            })
            .collect()
    }

    /// Selects the repository, or no longer.
    pub fn toggle_selected(window: u32, id: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.toggle_selected(&id, cx));
    }

    /// Shows the repository's settings below its row, or hides them.
    pub fn toggle_expanded(window: u32, id: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.toggle_expanded_repo(&id, cx));
    }

    /// Fetches, and fast-forwards the default branch when that is safe.
    pub fn pull(window: u32, id: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.pull_repos(vec![id], cx));
    }

    /// Reads the files that changed into the repository's index.
    pub fn update_index(window: u32, id: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.queue_index(&id, cx));
    }

    /// Builds the repository's index again from every file.
    pub fn rebuild_index(window: u32, id: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            app.index_repos(&[id], IndexJob::Rebuild, cx)
        });
    }

    /// Shows the repository in the file manager.
    pub fn reveal(id: String, _cx: &mut ModuleCx) {
        system::reveal(id);
    }

    /// Copies the repository's folder.
    pub fn copy_path(window: u32, id: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.copy_path(&id, cx));
    }

    /// Copies the option that makes tgrep use the index in `folder`.
    pub fn copy_index_option(folder: String, _cx: &mut ModuleCx) {
        system::copy(format!("--index-path \"{folder}\""));
    }

    /// Takes the repository out of the workspace.
    pub fn remove(window: u32, id: String, _cx: &mut ModuleCx) {
        ask(window, |app, cx| app.remove_repository(&id, cx));
    }

    /// How often to pull the repository, or without an `id` those selected;
    /// without an interval, never.
    pub fn set_pull_every(
        window: u32,
        id: Option<String>,
        every: Option<String>,
        _cx: &mut ModuleCx,
    ) {
        let every = every.and_then(|every| every.parse().ok());
        ask(window, |app, cx| {
            let ids = id.map_or_else(|| app.selected_ids(), |id| vec![id]);
            app.set_pull_every(&ids, every, cx);
        });
    }

    /// Where to keep the index of the repository, or without an `id` of
    /// those selected; without a location, where the app keeps them.
    pub fn set_location(
        window: u32,
        id: Option<String>,
        location: Option<Location>,
        _cx: &mut ModuleCx,
    ) {
        ask(window, |app, cx| {
            let ids = id.map_or_else(|| app.selected_ids(), |id| vec![id]);
            app.set_index_location(&ids, location.map(Into::into), cx);
        });
    }

    /// Where indexes are kept unless a repository says otherwise.
    pub fn set_default_location(window: u32, location: Location, _cx: &mut ModuleCx) {
        ask(window, |app, cx| {
            let mut settings = app.hub.read(cx).index_settings().clone();
            settings.location = match location {
                Location::Inside => None,
                Location::Outside => Some(IndexLocation::External),
            };
            app.set_index_settings(settings, cx);
        });
    }
}

/// How many of the rows shown are selected, as a header's box shows it.
pub fn chosen(selected: usize, shown: usize) -> Tick {
    match selected {
        0 => Tick::Off,
        n if n >= shown => Tick::On,
        _ => Tick::Some,
    }
}

fn list(app: &SearchApp, cx: &App) -> RepositoriesLook {
    let total = app.members.len();
    let rows: Vec<RepositoryLook> = app
        .managed_repos(cx)
        .into_iter()
        .map(|repo| repository(app, repo, cx))
        .collect();
    RepositoriesLook {
        any: total > 0,
        count: if rows.len() == total {
            format::plural(total, "repository", "repositories")
        } else {
            format!("{} of {total} shown", rows.len())
        },
        selected: app.selected_ids().len() as u32,
        tick: chosen(rows.iter().filter(|row| row.selected).count(), rows.len()),
        location: app.hub.read(cx).index_settings().location().into(),
        rows,
    }
}

fn repository(app: &SearchApp, repo: RepoView, cx: &App) -> RepositoryLook {
    let manager = &app.manager;
    let id = &repo.info.id;
    let tasks = TaskHub::global(cx);
    let tasks = tasks.read(cx);
    RepositoryLook {
        id: id.clone(),
        name: repo.info.name.clone(),
        branch: repo.info.branch.clone(),
        tags: repo.info.tags.iter().map(|tag| tag_label(tag)).collect(),
        pull_every: repo.info.pull_every.map(|every| every.to_string()),
        git: manager.is_git(id),
        index: repo.index_summary(),
        busy: repo.is_busy(),
        problem: matches!(
            repo.activity,
            IndexActivity::Failed(_) | IndexActivity::Missing
        ),
        missing: repo.activity == IndexActivity::Missing,
        pulling: tasks.is_pulling(id),
        pull: tasks.last_pull(id).map(|record| PullNote {
            ok: record.ok,
            text: format!(
                "{} · {}",
                record.summary,
                format::ago(record.at, SystemTime::now())
            ),
        }),
        selected: manager.selected.contains(id),
        expanded: manager.expanded.as_ref() == Some(id),
        location: app.hub.read(cx).own_index_location(id).map(Into::into),
        index_folder: repo.index_dir.as_deref().map(display_path),
        warning: repo.note.clone(),
    }
}

fn settings(app: &SearchApp, cx: &App) -> SettingsLook {
    let hub = app.hub.read(cx);
    let index = hub.index_settings();
    SettingsLook {
        location: index.location().into(),
        folder: display_path(&index.external_dir()),
        explorer: explorer(app),
    }
}

#[cfg(windows)]
fn explorer(app: &SearchApp) -> Option<ExplorerLook> {
    use dowse_core::app::shell::State;
    app.manager.explorer_state().map(|(_, state)| match state {
        State::Missing => ExplorerLook::Missing,
        State::Installed => ExplorerLook::Installed,
        State::Elsewhere => ExplorerLook::Elsewhere,
    })
}

#[cfg(not(windows))]
fn explorer(_: &SearchApp) -> Option<ExplorerLook> {
    None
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
