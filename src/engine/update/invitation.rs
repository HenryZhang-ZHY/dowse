//! Whether to invite users of the GPUI edition to try the nsh edition, and
//! what they answered, kept in `nsh-invitation.json`.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::engine::store;

/// How far the invitation has got, kept in `nsh-invitation.json`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Stage {
    /// Not announced yet.
    #[default]
    New,
    Announced,
    Declined,
}

/// The GPUI edition's invitation to try the nsh edition.
#[derive(Debug)]
pub struct Invitation {
    file: PathBuf,
    stage: Stage,
}

impl Invitation {
    /// Where no nsh edition is built, or what was answered cannot be read,
    /// there is no invitation.
    pub fn load(file: PathBuf, available: bool) -> Self {
        let stage = if available {
            Self::read(&file).unwrap_or_else(|error| {
                log::warn!("not inviting to the nsh edition: {error:#}");
                Stage::Declined
            })
        } else {
            Stage::Declined
        };
        Self { file, stage }
    }

    fn read(file: &Path) -> Result<Stage> {
        Ok(store::load_json(file, "nsh invitation file")?.unwrap_or_default())
    }

    /// Whether the status bar shows it.
    pub fn stands(&self) -> bool {
        self.stage != Stage::Declined
    }

    /// Whether to announce it now, which happens once.
    pub fn announce(&mut self) -> bool {
        let first = self.stage == Stage::New;
        if first {
            self.reach(Stage::Announced);
        }
        first
    }

    pub fn decline(&mut self) {
        if self.stands() {
            self.reach(Stage::Declined);
        }
    }

    fn reach(&mut self, stage: Stage) {
        self.stage = stage;
        if let Err(error) = store::save_json(&self.file, &stage) {
            log::warn!("could not save the nsh invitation: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Invitation;

    #[test]
    fn announces_once_and_stands_until_declined() {
        let dir = tempfile::tempdir().unwrap();
        let load = || Invitation::load(dir.path().join("nsh-invitation.json"), true);

        assert!(load().stands());
        assert!(load().announce());
        assert!(!load().announce());
        assert!(load().stands());

        load().decline();
        assert!(!load().announce());
        assert!(!load().stands());
    }

    #[test]
    fn is_not_made_where_no_nsh_edition_is_built() {
        let dir = tempfile::tempdir().unwrap();
        let mut invitation = Invitation::load(dir.path().join("nsh-invitation.json"), false);

        assert!(!invitation.announce());
        assert!(!invitation.stands());
    }

    #[test]
    fn an_unreadable_answer_counts_as_no_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nsh-invitation.json");
        std::fs::write(&file, "not json").unwrap();
        let mut invitation = Invitation::load(file.clone(), true);

        assert!(!invitation.announce());
        invitation.decline();
        assert!(!invitation.stands());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "not json");
    }
}
