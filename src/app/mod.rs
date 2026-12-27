//! What the desktop app does without its windows. Nothing here depends on
//! the UI.

pub mod editor;
pub mod format;
pub mod fuzzy;
#[cfg(windows)]
pub mod shell;

/// What dowse says about itself.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DESCRIPTION: &str = env!("CARGO_PKG_DESCRIPTION");
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
