use std::path::Path;

use crate::state::app::SearchApp;
use crate::state::bench::Bench;
use crate::state::windows;
use crate::state::windows::Opening;
use crate::state::work::act;

fn second_window(bench: &mut Bench, folder: &Path) -> SearchApp {
    std::fs::write(folder.join("a.txt"), "foo\n").unwrap();
    let folder = folder.to_path_buf();
    bench.act(move |_| {
        let app = windows().open_window(Opening::empty());
        app.add_repositories(vec![folder]);
        app
    })
}

fn is_gone(app: SearchApp) -> bool {
    app.page.try_get().is_none()
}

#[test]
fn a_window_closed_while_it_searches_lets_go_of_everything() {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = Bench::start();
    let app = second_window(&mut bench, folder.path());
    let tab = bench.act(move |_| {
        app.open_tab();
        app.tab().search_input.set("foo");
        app.run_search(false);
        let tab = app.tab();
        app.close_window();
        tab
    });
    bench.until("letting go of the window", move |_| is_gone(app));
    let left = bench.act(move |_| (tab.searching.try_get(), windows().count()));
    assert_eq!(left, (None, 1));
}

#[test]
fn a_window_can_close_itself_from_its_own_task() {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = Bench::start();
    let app = second_window(&mut bench, folder.path());
    bench.act(move |_| app.spawn(async move { act(|| app.close_window()) }));
    bench.until("letting go of the window", move |_| is_gone(app));
    assert_eq!(bench.act(|_| windows().count()), 1);
}

#[test]
fn a_repository_stays_open_while_another_window_uses_it() {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = Bench::start();
    let app = second_window(&mut bench, folder.path());
    let shared = folder.path().to_path_buf();
    bench.act(move |first| {
        first.add_repositories(vec![shared]);
        app.close_window();
    });
    bench.until("letting go of the window", move |_| is_gone(app));
    assert_eq!(bench.act(|first| first.repo_views().len()), 1);
    bench.act(|first| {
        first.tab().search_input.set("foo");
        first.run_search(false);
    });
    bench.until("the search", |first| first.tab().results.get().is_some());
}

#[test]
fn a_window_with_unsaved_repositories_asks_before_it_closes_beside_others() {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = Bench::start();
    let app = second_window(&mut bench, folder.path());
    assert!(!bench.act(move |_| app.should_close()));
    assert!(bench.act(|first| first.should_close()));
}
