//! What a user does in a window, on nsh's engine without a display.

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use dowse_core::launch::Command;
use dowse_native::{Start, prepare};
use nsh_core::geometry::point;
use nsh_engine::{EngineConfig, Environment, Os, Points, Size};
use nsh_testing::{DialogAnswer, DragOptions, Headless};

const PATIENCE: Duration = Duration::from_secs(20);

static STARTING: Mutex<()> = Mutex::new(());

struct Dowse {
    app: Headless,
    _config: tempfile::TempDir,
}

impl Dowse {
    fn start(command: Command) -> Self {
        let _one_at_a_time = STARTING.lock().unwrap_or_else(|held| held.into_inner());
        let config = tempfile::tempdir().unwrap();
        let (_, incoming) = async_channel::unbounded();
        prepare(Start {
            config_root: config.path().to_path_buf(),
            command,
            incoming,
        });
        let environment = Environment {
            os: Os::Windows,
            ..Environment::default()
        };
        let mut app = Headless::start(EngineConfig {
            viewport: Size::new(Points(1280.), Points(820.)),
            environment,
            ui_sets: dowse::ui_sets(),
            ..EngineConfig::new(dowse::pages())
        })
        .unwrap();
        app.wait_for_within("label:Menu", PATIENCE).unwrap();
        Self {
            app,
            _config: config,
        }
    }

    fn open(folders: &[&Path]) -> Self {
        Self::start(Command::Open {
            folders: folders.iter().map(|folder| folder.to_path_buf()).collect(),
            workspaces: Vec::new(),
        })
    }

    #[track_caller]
    fn see(&mut self, selector: &str) {
        self.app.wait_for_within(selector, PATIENCE).unwrap();
    }

    #[track_caller]
    fn see_no(&mut self, selector: &str) {
        self.app.wait_for_gone(selector, PATIENCE).unwrap();
    }

    #[track_caller]
    fn press(&mut self, selector: &str) {
        self.see(selector);
        self.app.press(selector).unwrap();
    }

    #[track_caller]
    fn search(&mut self, query: &str) {
        self.app.type_text(SEARCH, query).unwrap();
        self.app.submit(SEARCH).unwrap();
    }

    #[track_caller]
    fn top_of(&self, selector: &str) -> Points {
        let layout = self.app.screen().layout(selector).unwrap().unwrap();
        layout.bounds.origin.y
    }

    #[track_caller]
    fn copy(&mut self) -> String {
        self.app.set_clipboard(None);
        self.app.press_key("ctrl+c").unwrap();
        self.app.screen().clipboard().unwrap().to_string()
    }
}

const MAC: bool = cfg!(target_os = "macos");
const GO_BACK: &str = if MAC { "ctrl+-" } else { "alt+left" };
const TOGGLE_REGEX: &str = if MAC { "cmd+alt+r" } else { "alt+r" };
const SEARCH: &str = "label:Search code…  e.g. parse config lang:rust -path:tests";

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = folder.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    folder
}

#[test]
fn an_empty_window_offers_to_add_repositories() {
    let mut dowse = Dowse::start(Command::Start);
    dowse.see("Search across your repositories");
    dowse.see("text:No repositories yet");
}

#[test]
fn a_search_lists_matches_and_a_press_previews_the_file() {
    let repo = repo(&[
        ("src/main.rs", "fn main() {\n    needle();\n}\n"),
        ("notes.txt", "a needle in a haystack\n"),
        ("other.txt", "nothing\n"),
    ]);
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.search("needle");
    dowse.see("text:/2 results in 2 files/");
    dowse.press("label:Preview src/main.rs");
    dowse.see("label:Preview");
}

#[test]
fn a_preview_indents_tabs_as_the_snippets_do() {
    let repo = repo(&[("app.js", "\tneedle();\n\n\n\n\n\n\n\nfar();\n")]);
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.search("needle");
    dowse.press("label:Preview app.js");
    dowse.see("text:far();");
    let mut lines = dowse.app.screen().texts();
    lines.retain(|text| text.contains("needle();"));
    assert_eq!(lines, ["    needle();", "    needle();"]);
}

fn line(number: u32) -> String {
    format!("text:line {number} alpha beta")
}

fn a_preview_longer_than_the_window() -> (Dowse, tempfile::TempDir) {
    let text: String = (1..=300)
        .map(|number| match number {
            5 | 205 => format!("needle {number}\r\n"),
            _ => format!("line {number} alpha beta\r\n"),
        })
        .collect();
    let repo = repo(&[("notes.txt", &text)]);
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.search("needle");
    dowse.press("label:Preview notes.txt");
    dowse.see(&line(30));
    (dowse, repo)
}

#[test]
fn dragging_selects_text_without_scrolling_the_preview() {
    let (mut dowse, _repo) = a_preview_longer_than_the_window();
    let before = dowse.top_of(&line(30));
    let three_lines_down = point(Points(0.), Points(60.));
    dowse
        .app
        .drag(&line(25), three_lines_down, DragOptions::default())
        .unwrap();
    assert_eq!(dowse.top_of(&line(30)), before);
    let selected = dowse.copy();
    assert!(
        selected.contains("line 26 alpha beta\nline 27 alpha beta\nline 28"),
        "{selected:?}"
    );
}

#[test]
fn a_double_click_selects_a_word_without_scrolling_the_preview() {
    let (mut dowse, _repo) = a_preview_longer_than_the_window();
    let before = dowse.top_of(&line(30));
    dowse.press(&line(25));
    dowse.press(&line(25));
    assert_eq!(dowse.top_of(&line(30)), before);
    assert_eq!(dowse.copy(), "alpha");
}

#[test]
fn stepping_through_matches_scrolls_the_preview_there_and_back() {
    let (mut dowse, _repo) = a_preview_longer_than_the_window();
    dowse.app.press_key("f4").unwrap();
    dowse.see(&line(210));
    dowse.app.press_key("shift+f4").unwrap();
    dowse.see(&line(10));
}

#[test]
fn words_change_colour_with_the_theme() {
    let repo = repo(&[("notes.txt", "a needle in a haystack\n")]);
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.search("needle");
    dowse.see("text:/1 result in 1 file/");
    let colour = |dowse: &Dowse| {
        dowse
            .app
            .screen()
            .span_style("text:Snippets")
            .unwrap()
            .color
    };
    let before = colour(&dowse);
    dowse.press("label:More");
    dowse.press("text:Dark Theme");
    dowse.see_no("text:Dark Theme");
    assert_ne!(colour(&dowse), before);
}

fn two_languages() -> tempfile::TempDir {
    repo(&[
        ("src/main.rs", "fn needle() {}\n"),
        ("src/app.py", "needle = 1\nneedle = 2\n"),
    ])
}

#[test]
fn adding_a_folder_from_the_welcome_page_opens_the_search_page() {
    let repo = two_languages();
    let mut dowse = Dowse::start(Command::Start);
    dowse
        .app
        .on_open_dialog(vec![repo.path().to_path_buf()])
        .unwrap();
    dowse.press("role:button[Add Repositories…]");
    dowse.see("text:1 repository · 1 in scope");
    dowse.see("text:/^Searching all 1 repository/");
}

#[test]
fn a_language_facet_narrows_the_results_and_back_widens_them() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.search("needle");
    dowse.see("text:/3 results in 2 files/");
    dowse.press("label:Rust, 1");
    dowse.see("text:/showing 1 file/");
    dowse.see_no("label:Preview src/app.py");
    dowse.app.press_key(GO_BACK).unwrap();
    dowse.see("label:Preview src/app.py");
}

#[test]
fn matches_can_be_read_as_a_table() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.search("needle");
    dowse.see("label:Preview src/app.py");
    dowse.press("role:tab[Table]");
    dowse.see("label:Matching lines");
    dowse.press("text:needle = 2");
    dowse.see("label:Preview");
}

#[test]
fn a_query_that_is_no_regular_expression_says_so() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.app.press_key(TOGGLE_REGEX).unwrap();
    dowse.search("(unclosed");
    dowse.see("Invalid query");
}

#[test]
fn each_tab_keeps_its_own_search() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.search("needle");
    dowse.see("label:Preview src/app.py");
    dowse.app.press_key("ctrl+t").unwrap();
    dowse.see_no("label:Preview src/app.py");
    dowse.search("main");
    dowse.see("role:tab[main]");
    dowse.press("role:tab[needle]");
    dowse.see("label:Preview src/app.py");
    dowse.app.press_key("ctrl+w").unwrap();
    dowse.see_no("role:tab[needle]");
}

#[test]
fn f4_walks_through_the_matches_and_escape_closes_the_preview() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.search("needle");
    dowse.see("label:Preview src/app.py");
    dowse.app.press_key("f4").unwrap();
    dowse.see("label:Preview");
    dowse.app.press_key("escape").unwrap();
    dowse.see_no("label:Preview");
}

#[test]
fn a_command_runs_from_the_palette() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.see("text:/^Searching all 1 repository/");
    dowse.app.press_key("ctrl+k").unwrap();
    dowse.see("label:Command palette");
    dowse
        .app
        .type_text("text:Type a command, a tab, a tag or a qualifier…", "about")
        .unwrap();
    dowse.see("text:About dowse");
    dowse.app.press_key("enter").unwrap();
    dowse.see("text:/^Version /");
}

#[test]
fn the_menu_shows_the_repositories_page_and_back_leaves_it() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.see("text:/^Searching all 1 repository/");
    dowse.press("label:Menu");
    dowse.press("text:Repositories");
    dowse.press("text:Manage Repositories");
    dowse.see("role:tab[Workspace · 1]");
    dowse.app.press_key(GO_BACK).unwrap();
    dowse.see("text:/^Searching all 1 repository/");
}

fn name(folder: &tempfile::TempDir) -> String {
    let name = folder.path().file_name().unwrap();
    name.to_string_lossy().into_owned()
}

#[test]
fn a_tag_typed_for_a_repository_narrows_the_scope() {
    let (alice, bob) = (two_languages(), two_languages());
    let mut dowse = Dowse::open(&[alice.path(), bob.path()]);
    dowse.see("text:2 repositories · 2 in scope");
    dowse.app.press_key("ctrl+,").unwrap();
    dowse.press(&format!("text:{}", name(&alice)));
    let tags = "label:Add tags: mirror dev owner:alice project:billing";
    dowse.app.type_text(tags, "owner:alice").unwrap();
    dowse.app.submit(tags).unwrap();
    dowse.see("text:owner: alice");
    dowse.app.press_key("ctrl+,").unwrap();
    dowse.press("text:Narrow by tag");
    dowse.press("role:checkbox[owner: alice]");
    dowse.see("text:Searching 1 of 2 repositories");
}

#[test]
fn selected_repositories_are_removed_together() {
    let (one, two, three) = (two_languages(), two_languages(), two_languages());
    let mut dowse = Dowse::open(&[one.path(), two.path(), three.path()]);
    dowse.app.press_key("ctrl+,").unwrap();
    dowse.press(&format!("role:checkbox[Select {}]", name(&one)));
    dowse.press(&format!("role:checkbox[Select {}]", name(&two)));
    dowse.see("text:2 selected");
    dowse.press("role:button[Remove]");
    dowse.see("role:tab[Workspace · 1]");
    dowse.see(&format!("text:{}", name(&three)));
    dowse.see("Removed 2 repositories from this workspace");
}

#[test]
fn the_repositories_filter_can_leave_nothing() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.app.press_key("ctrl+,").unwrap();
    let filter = "label:Filter by name, path, branch or tag";
    dowse.see(filter);
    dowse.app.type_text(filter, "no such repository").unwrap();
    dowse.see("No repositories match the filter");
    dowse.press("label:Clear");
    dowse.see(&format!("text:{}", name(&repo)));
}

#[test]
fn where_indexes_are_kept_is_a_setting() {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.app.press_key("ctrl+,").unwrap();
    dowse.press("role:tab[Settings]");
    let outside = tempfile::tempdir().unwrap();
    dowse
        .app
        .on_open_dialog(vec![outside.path().to_path_buf()])
        .unwrap();
    dowse.press("role:button[Change Folder…]");
    dowse.see(&format!(
        "text:Outside the repository means under {}",
        outside.path().display()
    ));
    dowse.press("text:In the repository (.tgrep)");
    dowse.press("text:Outside the repository");
    dowse.see_no("text:In the repository (.tgrep)");
    dowse.press("role:tab[Workspace · 1]");
    dowse.press(&format!("text:{}", name(&repo)));
    dowse.see("text:Outside the repository (default)");
    dowse.see("text:/files indexed/");
}

#[test]
fn more_clones_at_once_can_be_allowed() {
    let mut dowse = Dowse::start(Command::Start);
    dowse.app.press_key("ctrl+,").unwrap();
    dowse.press("role:tab[Tasks]");
    dowse.see("No tasks");
    let shown = |dowse: &Dowse| -> Vec<usize> {
        let texts = dowse.app.screen().texts();
        texts.iter().filter_map(|text| text.parse().ok()).collect()
    };
    let before = shown(&dowse);
    dowse.press("label:Clones at once: more");
    dowse.app.settle();
    assert_eq!(shown(&dowse), [before[0] + 1, before[1]]);
}

#[test]
fn dropped_folders_join_the_workspace() {
    let repo = two_languages();
    let mut dowse = Dowse::start(Command::Start);
    let uri = format!(
        "file:///{}",
        repo.path().display().to_string().replace('\\', "/")
    );
    dowse
        .app
        .drop_files("Search across your repositories", vec![uri])
        .unwrap();
    dowse.see("text:1 repository · 1 in scope");
}

#[test]
fn the_developer_tools_open_in_a_window_of_their_own() {
    let mut dowse = Dowse::start(Command::Start);
    let before = dowse.app.window_ids().unwrap().len();
    dowse.app.press_key("f12").unwrap();
    dowse.app.settle();
    assert_eq!(dowse.app.window_ids().unwrap().len(), before + 1);
}

impl Dowse {
    fn search_windows(&mut self) -> Vec<String> {
        let mut ids = self.app.window_ids().unwrap();
        ids.retain(|id| id.starts_with("search-"));
        ids
    }

    fn close(&mut self, window: &str) {
        self.app.press_window_close(window).unwrap();
        self.app.settle();
    }
}

#[test]
fn closing_the_last_window_quits() {
    let mut dowse = Dowse::start(Command::Start);
    let window = dowse.search_windows().remove(0);
    dowse.close(&window);
    assert!(dowse.search_windows().is_empty());
    assert!(dowse.app.quit());
}

#[test]
fn closing_one_of_two_windows_leaves_the_other() {
    let mut dowse = Dowse::start(Command::Start);
    dowse.app.press_key("ctrl+shift+n").unwrap();
    dowse.app.settle();
    let windows = dowse.search_windows();
    assert_eq!(windows.len(), 2);
    dowse.close(&windows[1]);
    assert_eq!(dowse.search_windows(), windows[..1]);
    assert!(!dowse.app.quit());
}

fn close_an_unsaved_window_beside_another(answer: &str) -> usize {
    let repo = two_languages();
    let mut dowse = Dowse::open(&[repo.path()]);
    dowse.app.press_key("ctrl+shift+n").unwrap();
    dowse.app.settle();
    let unsaved = dowse.search_windows().remove(0);
    let answer = answer.to_string();
    dowse
        .app
        .on_dialog(move |_| DialogAnswer::Press(answer.clone()));
    dowse.close(&unsaved);
    dowse.search_windows().len()
}

#[test]
fn an_unsaved_workspace_can_be_thrown_away_with_its_window() {
    assert_eq!(close_an_unsaved_window_beside_another("Don't Save"), 1);
}

#[test]
fn cancelling_keeps_the_window_of_an_unsaved_workspace() {
    assert_eq!(close_an_unsaved_window_beside_another("Cancel"), 2);
}
