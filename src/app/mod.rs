//! What the desktop app does whichever toolkit draws it: both editions,
//! GPUI (`src/ui`) and nsh (`crates/dowse-nsh`), use these. Nothing here
//! depends on either.

pub mod editor;
pub mod format;
pub mod fuzzy;
#[cfg(windows)]
pub mod shell;

/// What dowse says about itself, whichever edition it is.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DESCRIPTION: &str = env!("CARGO_PKG_DESCRIPTION");
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
