//! Lucide's icons and dowse's mark, compiled into the program and drawn in
//! any colour.

use std::cell::RefCell;
use std::collections::HashMap;

use nsh_core::prelude::*;

macro_rules! icons {
    ($($name:ident = $file:literal,)*) => {
        /// The app's icons.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PropEnum)]
        pub enum Icon {
            $($name,)*
        }

        impl Default for Icon {
            /// The app's own mark.
            fn default() -> Self {
                Self::Dowse
            }
        }

        impl Icon {
            fn svg(self) -> &'static str {
                match self {
                    $(Icon::$name => include_str!(concat!("../../../../assets/icons/", $file, ".svg")),)*
                }
            }
        }
    };
}

icons! {
    AppWindow = "app-window",
    Archive = "archive",
    ArrowLeft = "arrow-left",
    ArrowRight = "arrow-right",
    Bug = "bug",
    CaseSensitive = "case-sensitive",
    Check = "check",
    ChevronDown = "chevron-down",
    ChevronLeft = "chevron-left",
    ChevronRight = "chevron-right",
    ChevronUp = "chevron-up",
    CircleStop = "circle-stop",
    CircleUser = "circle-user",
    ClipboardCopy = "clipboard-copy",
    CloudDownload = "cloud-download",
    Command = "command",
    Copy = "copy",
    Download = "download",
    Ellipsis = "ellipsis",
    EllipsisVertical = "ellipsis-vertical",
    FileCode = "file-code",
    FilePlus = "file-plus",
    Folder = "folder",
    FolderGit2 = "folder-git-2",
    FolderOpen = "folder-open",
    Funnel = "funnel",
    GitBranch = "git-branch",
    GitCommitHorizontal = "git-commit-horizontal",
    GitFork = "git-fork",
    Github = "github",
    Hammer = "hammer",
    HardDrive = "hard-drive",
    Info = "info",
    Layers = "layers",
    ListChecks = "list-checks",
    ListX = "list-x",
    LoaderCircle = "loader-circle",
    Lock = "lock",
    Menu = "menu",
    Minus = "minus",
    Moon = "moon",
    MousePointerClick = "mouse-pointer-click",
    PanelLeft = "panel-left",
    PanelRight = "panel-right",
    Plus = "plus",
    RefreshCw = "refresh-cw",
    Regex = "regex",
    RotateCw = "rotate-cw",
    Rows3 = "rows-3",
    Save = "save",
    Search = "search",
    Settings = "settings",
    SquareArrowOutUpRight = "square-arrow-out-up-right",
    Table = "table",
    Tag = "tag",
    TextSearch = "text-search",
    Timer = "timer",
    Trash = "trash",
    TriangleAlert = "triangle-alert",
    Users = "users",
    WholeWord = "whole-word",
    Close = "x",
    Dowse = "dowse",
}

/// `svg` as a URI an image can show.
fn data_uri(svg: &str) -> String {
    let mut uri = String::from("data:image/svg+xml,");
    for byte in svg.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

thread_local! {
    static URIS: RefCell<HashMap<Icon, SharedString>> = RefCell::default();
}

fn source(icon: Icon) -> SharedString {
    URIS.with(|uris| {
        uris.borrow_mut()
            .entry(icon)
            .or_insert_with(|| data_uri(icon.svg()).into())
            .clone()
    })
}

/// `icon`, `size` points square. It is decoration: what it stands on says
/// what it means.
pub fn icon(icon: Icon, size: f32) -> nsh_core::element::Image {
    image(source(icon)).size(px(size)).flex_none()
}

/// An icon that follows state.
pub fn live_icon(icon: impl Fn() -> Icon + 'static, size: f32) -> nsh_core::element::Image {
    image(move || source(icon())).size(px(size)).flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_becomes_a_uri_without_reserved_characters() {
        assert_eq!(
            data_uri("<a b=\"#1\"/>"),
            "data:image/svg+xml,%3Ca%20b%3D%22%231%22%2F%3E"
        );
    }
}
