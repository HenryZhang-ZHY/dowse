//! What the app asks of the desktop: the clipboard, other programs, file
//! dialogs and quitting. The answers nsh gives are only worth waiting for
//! where a dialog was shown.

use std::path::{Path, PathBuf};

use nsh_core::prelude::*;

pub fn copy(text: impl Into<String>) {
    drop(set_clipboard_text(text));
}

/// Show `path` in the file manager.
pub fn reveal(path: impl Into<PathBuf>) {
    drop(reveal_path(path));
}

/// Open `path` with the program the desktop has for it.
pub fn open(path: impl Into<PathBuf>) {
    drop(open_path(path));
}

pub fn browse(url: impl Into<String>) {
    drop(open_url(url));
}

/// Switch between the light and the dark appearance.
pub fn toggle_appearance() {
    set_color_scheme(if dark() {
        Appearance::Light
    } else {
        Appearance::Dark
    });
}

pub fn quit() {
    nsh_core::element::desktop::quit();
}

/// Ask for folders; none when the user cancelled.
pub async fn pick_folders(confirm: &str) -> Vec<PathBuf> {
    let picked = file_dialog().button_label(confirm).open_folders().await;
    picked.unwrap_or_else(|error| {
        log::warn!("could not ask for folders: {error}");
        Vec::new()
    })
}

pub async fn pick_folder(confirm: &str) -> Option<PathBuf> {
    let picked = file_dialog().button_label(confirm).open_folder().await;
    picked.unwrap_or_else(|error| {
        log::warn!("could not ask for a folder: {error}");
        None
    })
}

pub async fn pick_file(confirm: &str, kind: &str, extension: &str) -> Option<PathBuf> {
    let picked = file_dialog()
        .button_label(confirm)
        .filter(FileFilter::new(kind, [extension]))
        .open_file()
        .await;
    picked.unwrap_or_else(|error| {
        log::warn!("could not ask for a file: {error}");
        None
    })
}

/// Ask where to save a file suggested to be called `name` in `directory`.
pub async fn pick_new_file(directory: &Path, name: &str) -> Option<PathBuf> {
    let picked = file_dialog()
        .directory(directory)
        .file_name(name)
        .save_file()
        .await;
    picked.unwrap_or_else(|error| {
        log::warn!("could not ask where to save: {error}");
        None
    })
}

/// Ask the user to choose one of `choices`, given as id and label with the
/// one that changes nothing last. `None` when that one was chosen.
pub async fn choose(title: &str, detail: &str, choices: &[(&str, &str)]) -> Option<String> {
    let mut dialog = nsh_base::alert_dialog()
        .title(title.to_string())
        .description(detail.to_string());
    let last = choices.len() - 1;
    for (index, (id, label)) in choices.iter().enumerate() {
        dialog = if index == last {
            dialog.cancel(id.to_string(), label.to_string())
        } else {
            dialog.action(id.to_string(), label.to_string())
        };
    }
    let chosen = dialog.show().await.ok()?.action?;
    (chosen != choices[last].0).then(|| chosen.to_string())
}
