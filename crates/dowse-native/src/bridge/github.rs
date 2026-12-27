//! Cloning an owner's repositories from GitHub, but for the repositories
//! themselves.

use nsh_core::prelude::*;

use super::{ask, view};
use crate::components::ui::Icon;
use crate::entity::App;
use crate::state::app::SearchApp;
use crate::state::manager::ListingState;
use crate::state::tasks::TaskHub;
use dowse_core::app::format;
use dowse_core::engine::github::{self, CloneMode};
use dowse_core::engine::tasks::TaskKind;

/// Cloning from GitHub, in a window's repositories page.
#[module]
pub struct Github;

/// What a place says when it has nothing else to show.
#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct Nothing {
    pub icon: Icon,
    pub title: String,
    pub detail: String,
}

/// How much of a repository to clone.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct ModeLook {
    pub label: String,
    pub detail: String,
}

impl From<CloneMode> for ModeLook {
    fn from(mode: CloneMode) -> Self {
        Self {
            label: mode.label().into(),
            detail: mode.describe().into(),
        }
    }
}

/// Cloning from GitHub, but for the repositories themselves.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct GithubLook {
    /// What the listing says of itself.
    pub said: String,
    pub failed: bool,
    pub loading: bool,
    /// There are repositories, shown or not.
    pub listed: bool,
    pub me: Option<String>,
    pub forks: bool,
    pub archived: bool,
    /// `3 of 40 shown`.
    pub shown: String,
    /// There are repositories to show.
    pub any: bool,
    /// Why there are none, once that is known.
    pub nothing: Option<Nothing>,
    pub mode: ModeLook,
    pub pull_every: Option<String>,
    /// `Clone 3 repositories`.
    pub clone: String,
    pub can_clone: bool,
    /// Where each clone goes.
    pub destination: String,
}

#[module]
impl Github {
    /// Cloning from GitHub, but for the repositories themselves.
    pub fn look(window: u32, _cx: &mut ModuleCx) -> Memo<GithubLook> {
        view(window, look_of)
    }

    /// How much of a repository can be cloned.
    pub fn modes() -> Vec<ModeLook> {
        CloneMode::ALL.into_iter().map(Into::into).collect()
    }

    /// How much of each repository to clone, by its label.
    pub fn set_mode(window: u32, label: String, _cx: &mut ModuleCx) {
        let mode = CloneMode::ALL
            .into_iter()
            .find(|mode| mode.label() == label);
        if let Some(mode) = mode {
            ask(window, |app, cx| {
                app.manager.github.mode = mode;
                cx.notify();
            });
        }
    }

    /// How often to pull the clones; without an interval, never.
    pub fn set_pull_every(window: u32, every: Option<String>, _cx: &mut ModuleCx) {
        let every = every.and_then(|every| every.parse().ok());
        ask(window, |app, cx| {
            app.manager.github.pull_every = every;
            cx.notify();
        });
    }
}

fn look_of(app: &SearchApp, cx: &App) -> GithubLook {
    let github = &app.manager.github;
    let listed = github.listing.repos().len();
    let (said, failed) = said(app);
    let picked = github.selected.len();
    let root = app.destination_root();
    GithubLook {
        said,
        failed,
        loading: github.listing.is_loading(),
        listed: listed > 0,
        me: github.me.clone(),
        forks: github.forks,
        archived: github.archived,
        shown: match (github.visible.len(), listed) {
            (_, 0) => String::new(),
            (shown, listed) if shown == listed => format!("{shown} shown"),
            (shown, listed) => format!("{shown} of {listed} shown"),
        },
        any: !github.visible.is_empty(),
        nothing: nothing(app),
        mode: github.mode.into(),
        pull_every: github.pull_every.map(|every| every.to_string()),
        clone: match picked {
            0 => "Clone".into(),
            picked => format!(
                "Clone {}",
                format::plural(picked, "repository", "repositories")
            ),
        },
        can_clone: picked > 0 && root.is_some(),
        destination: match root {
            Some(root) => format!(
                "Each goes to {}, tagged owner:<owner>, and joins this workspace when it finishes. Clones run in the background, {} at a time; see Tasks.",
                github::clone_destination(&root, "<owner>/<name>").display(),
                TaskHub::global(cx).read(cx).limit(TaskKind::Clone)
            ),
            None => {
                "Choose the folder clones go under; each goes to <folder>/<owner>/<name>.".into()
            }
        },
    }
}

/// What the listing says of itself, and whether that is an error.
fn said(app: &SearchApp) -> (String, bool) {
    let listing = &app.manager.github.listing;
    let owner = &listing.owner;
    let listed = listing.repos().len();
    let repositories = format::plural(listed, "repository", "repositories");
    let said = match &listing.state {
        ListingState::NotLoaded => String::new(),
        ListingState::Loading => match listing.progress.pages {
            0 => format!("Listing the repositories of {owner}…"),
            pages => format!(
                "Listing {owner}… {repositories}, {} of {pages} pages",
                listing.progress.pages_done
            ),
        },
        ListingState::Loaded => format!("{repositories} of {owner}"),
        ListingState::Stopped if listed == 0 => {
            format!("Stopped before GitHub answered for {owner}")
        }
        ListingState::Stopped => format!("Stopped after {repositories} of {owner}"),
        ListingState::Failed(error) if listed > 0 => {
            return (format!("{repositories} listed, then: {error}"), true);
        }
        ListingState::Failed(error) => return (error.clone(), true),
    };
    (said, false)
}

fn nothing(app: &SearchApp) -> Option<Nothing> {
    let github = &app.manager.github;
    if !github.visible.is_empty() {
        return None;
    }
    let listed = github.listing.repos().len();
    let (icon, title, detail) = match &github.listing.state {
        ListingState::NotLoaded | ListingState::Loading => return None,
        ListingState::Failed(error) if listed == 0 => (
            Icon::Github,
            "Could not list the repositories",
            error.as_str(),
        ),
        ListingState::Stopped if listed == 0 => (
            Icon::CircleStop,
            "Listing stopped",
            "List again to see the owner's repositories.",
        ),
        _ if listed == 0 => (
            Icon::Search,
            "The owner has no repositories you can see",
            "",
        ),
        _ => (
            Icon::Search,
            "No repositories match; forks and archived ones are hidden unless ticked",
            "",
        ),
    };
    Some(Nothing {
        icon,
        title: title.into(),
        detail: detail.into(),
    })
}
