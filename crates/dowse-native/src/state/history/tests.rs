use std::path::Path;
use std::sync::Arc;

use super::SETTLE_AFTER;
use crate::state::app::Page;
use crate::state::bench::Bench;
use crate::state::preview::PreviewFile;
use crate::state::scroll::ListOffset;
use dowse_core::engine::facets::FacetKind;
use dowse_core::engine::repo::RepoInfo;

fn type_query(bench: &mut Bench, text: &'static str) {
    bench.act(move |app| {
        app.tab().search_input.set(text);
        app.run_search(true);
    });
}

fn pause(bench: &mut Bench) {
    bench.pass(SETTLE_AFTER);
}

fn pattern(bench: &mut Bench) -> String {
    bench.act(|app| app.tab().query().pattern)
}

fn page(bench: &mut Bench) -> Page {
    bench.act(|app| app.page.get())
}

fn back(bench: &mut Bench) {
    bench.act(|app| app.go_back());
}

fn forward(bench: &mut Bench) {
    bench.act(|app| app.go_forward());
}

fn can_go(bench: &mut Bench) -> (bool, bool) {
    bench.act(|app| (app.can_go_back(), app.can_go_forward()))
}

fn show_page(bench: &mut Bench, page: Page) {
    bench.act(move |app| app.show_page(page));
}

fn toggle_language(bench: &mut Bench, language: &'static str) {
    bench.act(move |app| app.toggle_facet(FacetKind::Language, language.into()));
}

fn language(bench: &mut Bench) -> Option<String> {
    bench.act(|app| {
        let filter = app.tab().facet_filter.get();
        filter.get(&FacetKind::Language).map(str::to_string)
    })
}

fn repo(root: &Path) -> Arc<RepoInfo> {
    for name in ["a.txt", "b.txt"] {
        std::fs::write(root.join(name), "one\ntwo\nthree\n").unwrap();
    }
    Arc::new(RepoInfo {
        id: "test".into(),
        name: "test".into(),
        root: root.to_path_buf(),
        branch: None,
        tags: Vec::new(),
        pull_every: None,
    })
}

fn pick(bench: &mut Bench, repo: &Arc<RepoInfo>, path: &'static str, line: usize) {
    let repo = repo.clone();
    bench.act(move |app| {
        let file = PreviewFile {
            repo,
            path: path.into(),
            language: None,
        };
        app.pick_hit(file, line);
    });
}

fn previewed(bench: &mut Bench) -> Option<String> {
    bench.act(|app| Some(app.tab().preview.file.get()?.path))
}

fn search_files(bench: &mut Bench, root: &Path, count: usize) {
    for index in 0..count {
        std::fs::write(root.join(format!("{index:03}.txt")), "foo\n").unwrap();
    }
    bench.add_folder(root);
}

fn search_and_settle(bench: &mut Bench, text: &'static str) {
    type_query(bench, text);
    pause(bench);
    bench.until("the search", |app| {
        !app.tab().searching.get() && app.tab().results.get().is_some()
    });
}

fn result_count(bench: &mut Bench) -> usize {
    bench.act(|app| {
        let results = app.tab().results.get();
        results.map_or(0, |results| results.visible.len())
    })
}

fn scroll_top(bench: &mut Bench) -> usize {
    bench.act(|app| app.tab().scroll.top().index)
}

#[test]
fn going_back_scrolls_the_results_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut bench = Bench::start();
    search_files(&mut bench, dir.path(), 60);
    search_and_settle(&mut bench, "foo");
    assert_eq!(result_count(&mut bench), 60);
    bench.act(|app| {
        app.tab().scroll.scroll_to(ListOffset {
            index: 40,
            offset: 0.,
        })
    });

    search_and_settle(&mut bench, "fo");
    assert_eq!(scroll_top(&mut bench), 0);
    back(&mut bench);
    bench.until("the search before", |app| !app.tab().searching.get());
    assert_eq!(
        (pattern(&mut bench), scroll_top(&mut bench)),
        ("foo".into(), 40)
    );
    forward(&mut bench);
    bench.until("the search after", |app| !app.tab().searching.get());
    assert_eq!(
        (pattern(&mut bench), scroll_top(&mut bench)),
        ("fo".into(), 0)
    );
}

#[test]
fn typing_a_new_search_after_a_pause_is_a_step() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    pause(&mut bench);
    type_query(&mut bench, "bar");
    assert_eq!(can_go(&mut bench), (true, false));

    back(&mut bench);
    assert_eq!(pattern(&mut bench), "foo");
    assert_eq!(can_go(&mut bench), (false, true));

    forward(&mut bench);
    assert_eq!(pattern(&mut bench), "bar");
    assert_eq!(can_go(&mut bench), (true, false));
}

#[test]
fn repositories_page_is_a_step_both_ways() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    show_page(&mut bench, Page::Repositories);
    assert_eq!(can_go(&mut bench), (true, false));

    back(&mut bench);
    assert_eq!(page(&mut bench), Page::Search);
    assert_eq!(pattern(&mut bench), "foo");
    assert_eq!(can_go(&mut bench), (false, true));

    forward(&mut bench);
    assert_eq!(page(&mut bench), Page::Repositories);
    assert_eq!(can_go(&mut bench), (true, false));
}

#[test]
fn back_from_repositories_passes_through_earlier_searches() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    pause(&mut bench);
    type_query(&mut bench, "bar");
    show_page(&mut bench, Page::Repositories);

    back(&mut bench);
    assert_eq!(
        (page(&mut bench), pattern(&mut bench)),
        (Page::Search, "bar".into())
    );
    back(&mut bench);
    assert_eq!(
        (page(&mut bench), pattern(&mut bench)),
        (Page::Search, "foo".into())
    );
    forward(&mut bench);
    forward(&mut bench);
    assert_eq!(page(&mut bench), Page::Repositories);
}

#[test]
fn leaving_repositories_other_than_back_is_a_new_step() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    show_page(&mut bench, Page::Repositories);
    show_page(&mut bench, Page::Search);
    assert_eq!(can_go(&mut bench), (true, false));

    back(&mut bench);
    assert_eq!(page(&mut bench), Page::Repositories);
    back(&mut bench);
    assert_eq!(
        (page(&mut bench), pattern(&mut bench)),
        (Page::Search, "foo".into())
    );
}

#[test]
fn new_step_from_repositories_drops_forward() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    pause(&mut bench);
    type_query(&mut bench, "bar");
    pause(&mut bench);
    back(&mut bench);
    assert_eq!(can_go(&mut bench), (false, true));

    show_page(&mut bench, Page::Repositories);
    assert_eq!(can_go(&mut bench), (true, false));
}

#[test]
fn switching_tabs_leaves_repositories_as_a_step_of_the_old_tab() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    show_page(&mut bench, Page::Repositories);
    bench.act(|app| app.open_tab());
    assert_eq!(page(&mut bench), Page::Search);
    assert_eq!(can_go(&mut bench), (false, false));

    bench.act(|app| app.activate_tab(0));
    assert_eq!(
        (page(&mut bench), pattern(&mut bench)),
        (Page::Search, "foo".into())
    );
    back(&mut bench);
    assert_eq!(page(&mut bench), Page::Repositories);
}

#[test]
fn back_still_leaves_repositories_after_the_workspace_changes() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    pause(&mut bench);
    type_query(&mut bench, "bar");
    show_page(&mut bench, Page::Repositories);
    bench.act(|app| app.reset_search());
    assert_eq!(can_go(&mut bench), (true, false));

    back(&mut bench);
    assert_eq!(
        (page(&mut bench), pattern(&mut bench)),
        (Page::Search, "bar".into())
    );
    assert_eq!(can_go(&mut bench), (false, true));
}

#[test]
fn filtering_a_settled_search_is_a_step() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    pause(&mut bench);
    toggle_language(&mut bench, "Rust");
    assert_eq!(can_go(&mut bench), (true, false));

    back(&mut bench);
    assert_eq!(
        (pattern(&mut bench), language(&mut bench)),
        ("foo".into(), None)
    );
    forward(&mut bench);
    assert_eq!(language(&mut bench).as_deref(), Some("Rust"));

    bench.act(|app| app.clear_facet(&FacetKind::Language));
    back(&mut bench);
    assert_eq!(language(&mut bench).as_deref(), Some("Rust"));
}

#[test]
fn filtering_while_typing_is_part_of_the_same_step() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    toggle_language(&mut bench, "Rust");
    assert_eq!(can_go(&mut bench), (false, false));

    type_query(&mut bench, "bar");
    back(&mut bench);
    assert_eq!(
        (pattern(&mut bench), language(&mut bench)),
        ("foo".into(), Some("Rust".into()))
    );
}

#[test]
fn clearing_a_filter_that_is_not_set_is_no_step() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    pause(&mut bench);
    bench.act(|app| app.clear_facet(&FacetKind::Language));
    assert_eq!(can_go(&mut bench), (false, false));
}

#[test]
fn previewing_another_file_is_a_step() {
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    pause(&mut bench);
    pick(&mut bench, &repo, "a.txt", 1);
    pick(&mut bench, &repo, "a.txt", 3);
    pick(&mut bench, &repo, "b.txt", 2);

    back(&mut bench);
    assert_eq!(previewed(&mut bench).as_deref(), Some("a.txt"));
    back(&mut bench);
    assert_eq!(previewed(&mut bench), None);
    assert_eq!(can_go(&mut bench), (false, true));
    forward(&mut bench);
    forward(&mut bench);
    assert_eq!(previewed(&mut bench).as_deref(), Some("b.txt"));
}

#[test]
fn previewing_while_typing_is_part_of_the_same_step() {
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    pick(&mut bench, &repo, "a.txt", 1);
    assert_eq!(can_go(&mut bench), (false, false));
}

#[test]
fn searching_again_in_the_background_does_not_delay_the_step() {
    let mut bench = Bench::start();
    type_query(&mut bench, "foo");
    for _ in 0..3 {
        bench.pass(SETTLE_AFTER / 2);
        bench.act(|app| app.schedule_search(true));
    }
    type_query(&mut bench, "bar");
    assert_eq!(can_go(&mut bench), (true, false));
}

#[test]
fn each_keystroke_waits_again() {
    let mut bench = Bench::start();
    type_query(&mut bench, "f");
    bench.pass(SETTLE_AFTER / 2);
    type_query(&mut bench, "fo");
    bench.pass(SETTLE_AFTER / 2);
    type_query(&mut bench, "x");
    assert_eq!(can_go(&mut bench), (false, false));
}
