//! The newer release, if there is one, and installing it.

use std::time::SystemTime;

use nsh_core::prelude::*;

use crate::state::updates;
use crate::state::updates::{Install, automatic_note};
use dowse_core::app::format;
use dowse_core::engine::update::install::Progress;
use dowse_core::engine::update::release::current_version;

/// Updates of dowse.
#[module]
pub struct Updates;

/// How things stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum Standing {
    #[default]
    Checking,
    CheckFailed,
    UpToDate,
    Available,
    Installing,
    Installed,
}

/// Updates of dowse.
#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct UpdatesLook {
    pub standing: Standing,
    /// The version that runs.
    pub current: String,
    /// The newer one.
    pub version: String,
    pub notes: String,
    /// The release's web page.
    pub page: String,
    pub skipped: bool,
    /// Why this copy of dowse cannot replace itself.
    pub cannot_install: Option<String>,
    /// What went wrong, looking or installing.
    pub error: Option<String>,
    /// How long ago dowse looked.
    pub checked: Option<String>,
    pub restarting: bool,
    /// How far the install is, of 1, when that is known.
    pub fraction: Option<f32>,
    pub progress: String,
    /// Whether dowse looks on its own, and where to change it.
    pub automatic: String,
}

#[module]
impl Updates {
    /// How things stand.
    pub fn look(_cx: &mut ModuleCx) -> Memo<UpdatesLook> {
        super::kept(look_of)
    }
}

fn look_of() -> UpdatesLook {
    let automatic = automatic_note().to_string();
    let hub = updates();
    let base = UpdatesLook {
        current: current_version().to_string(),
        automatic,
        ..Default::default()
    };
    let Some(release) = hub.newer() else {
        let error = hub.check_error();
        return UpdatesLook {
            standing: match &error {
                _ if hub.checking() => Standing::Checking,
                Some(_) => Standing::CheckFailed,
                None => Standing::UpToDate,
            },
            error,
            checked: hub
                .checked_at()
                .map(|at| format::ago(at, SystemTime::now())),
            ..base
        };
    };
    let version = release.version.to_string();
    match hub.install_state() {
        Install::Done(version) => UpdatesLook {
            standing: Standing::Installed,
            version: version.to_string(),
            restarting: hub.restarting(),
            ..base
        },
        Install::Running(progress) => {
            let (fraction, progress) = how_far(&progress);
            UpdatesLook {
                standing: Standing::Installing,
                version,
                fraction,
                progress,
                ..base
            }
        }
        state => UpdatesLook {
            standing: Standing::Available,
            version,
            notes: release.notes,
            page: release.page,
            skipped: hub.offer().is_none(),
            cannot_install: hub.cannot_install(),
            error: match state {
                Install::Failed(error) => Some(error),
                _ => None,
            },
            ..base
        },
    }
}

/// How far the install is, of 1 when that is known, and in words.
fn how_far(progress: &Progress) -> (Option<f32>, String) {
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
}
