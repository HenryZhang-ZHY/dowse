//! dowse's pages, written in TSX (`app/`) over what `dowse-native` exports,
//! as the program and its tests run them.

use nsh_core::element::Registry;
use nsh_engine::Bundle;

/// What the desktop knows the app by, as in packaging/macos/Info.plist. GTK
/// takes no id without a dot in it.
pub const APP_ID: &str = "io.github.henryzhang-zhy.dowse";

/// The pages, compiled by build.rs.
pub fn pages() -> Bundle {
    // SAFETY: the bytecode comes from this build, by the nsh it runs on.
    unsafe { Bundle::bytecode(include_bytes!(concat!(env!("OUT_DIR"), "/pages.nshc")).to_vec()) }
        .with_source_map(include_str!(concat!(env!("OUT_DIR"), "/pages.js.map")))
        .with_app_id(Some(APP_ID))
}

/// What the pages import.
pub fn ui_sets() -> Vec<Registry> {
    vec![nsh_base::registry(), dowse_native::registry()]
}
