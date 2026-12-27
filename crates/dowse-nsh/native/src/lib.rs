//! What dowse's nsh edition keeps in Rust: the app's state, and the views
//! drawn from more than fits on a screen. The pages are TSX
//! (`crates/dowse-nsh/app`) and import what [`registry`] lists;
//! `docs/nsh-edition.md` says where the line runs.

pub mod bridge;
mod components;
pub mod entity;
pub mod state;
pub mod system;

use nsh_core::prelude::*;

pub use bridge::shell::{Start, prepare};

/// What the pages import from `dowse-native`.
#[native_module("dowse-native")]
fn native(registry: &mut Registry) {
    registry
        .register::<components::icon::Icon>()
        .register::<components::field::Field>()
        .register::<components::snippets::Snippets>()
        .register::<components::table::MatchTable>()
        .register::<components::preview_text::PreviewText>()
        .register::<components::remotes::RemoteRepositories>()
        .register::<components::records::LogRecords>()
        .module::<bridge::shell::Shell>()
        .module::<bridge::search::Search>()
        .module::<bridge::repositories::Repositories>()
        .module::<bridge::github::Github>()
        .module::<bridge::tasks::Tasks>()
        .module::<bridge::updates::Updates>()
        .module::<bridge::palette::Palette>()
        .module::<bridge::tools::Tools>();
}
