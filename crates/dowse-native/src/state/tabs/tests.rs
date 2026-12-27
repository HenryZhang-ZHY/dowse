use std::time::Duration;

use nsh_core::prelude::*;

use crate::state::app::SearchApp;
use crate::state::bench::Bench;
use crate::state::tabs::SearchTab;

fn folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("a.txt"), "foo\nfoo\n").unwrap();
    folder
}

fn search(app: SearchApp, text: &str) {
    app.tab().search_input.set(text);
    app.run_search(false);
}

fn found(app: SearchApp) -> bool {
    !app.tab().searching.get() && app.tab().results.get().is_some()
}

fn searched(text: &'static str) -> (tempfile::TempDir, Bench) {
    let folder = folder();
    let mut bench = Bench::start();
    bench.add_folder(folder.path());
    bench.act(move |app| search(app, text));
    bench.until("the search", found);
    (folder, bench)
}

fn is_gone(tab: SearchTab) -> bool {
    tab.searching.try_get().is_none()
}

#[test]
fn a_tab_closed_while_it_searches_leaves_the_others_working() {
    let (_folder, mut bench) = searched("foo");
    let closed = bench.act(|app| {
        app.open_tab();
        search(app, "fo");
        let tab = app.tab();
        app.close_tab(1);
        tab
    });
    bench.until("letting go of the tab", move |_| is_gone(closed));
    bench.pass(Duration::from_secs(2));
    bench.act(|app| search(app, "foo"));
    bench.until("another search", found);
}

#[test]
fn closing_a_tab_before_the_one_shown_keeps_that_one_shown() {
    let (_folder, mut bench) = searched("foo");
    let shown = bench.act(|app| {
        app.open_tab();
        let shown = app.tab();
        app.close_tab(0);
        (shown.id, app.tab().id, app.active_tab.get())
    });
    assert_eq!(shown.0, shown.1);
    assert_eq!(shown.2, 0);
}

#[test]
fn a_view_that_outlives_its_tab_can_still_report_to_it() {
    let (_folder, mut bench) = searched("foo");
    let closed = bench.act(|app| {
        app.open_tab();
        let tab = app.tab();
        app.close_tab(1);
        tab
    });
    bench.until("letting go of the tab", move |_| is_gone(closed));
    bench.act(move |_| {
        closed.scroll.set_top(Default::default());
        closed.search_input.set_focused(false);
    });
}

#[test]
fn closing_the_last_tab_empties_it() {
    let (_folder, mut bench) = searched("foo");
    let left = bench.act(|app| {
        app.close_tab(0);
        let tab = app.tab();
        (tab.query().is_empty(), tab.results.get().is_none())
    });
    assert_eq!(left, (true, true));
}

#[test]
fn moving_the_cursor_wakes_only_what_follows_it() {
    let (_folder, mut bench) = searched("foo");
    bench.act(|app| {
        let results = app.tab().results.get().unwrap();
        app.pick_hit(results.file(0).unwrap().into(), 1);
    });
    bench.until("the preview", |app| app.tab().preview.loaded().is_some());
    let runs = bench.act(|app| {
        let preview = app.tab().preview;
        app.owner.run(|| {
            let (file, cursor) = (stored(0), stored(0));
            effect(move || {
                preview.file.get();
                preview.loaded();
                preview.reveals();
                file.with(|runs| *runs += 1);
            });
            effect(move || {
                preview.current_offset();
                cursor.with(|runs| *runs += 1);
            });
            (file, cursor)
        })
    });
    let count = move |_: SearchApp| (runs.0.get(), runs.1.get());
    let before = bench.act(count);
    bench.act(|app| app.tab().preview.cursor_moved(5));
    let after = bench.act(count);
    assert_eq!((after.0 - before.0, after.1 - before.1), (0, 1));
}

#[test]
fn a_table_sorts_up_then_down_then_as_found() {
    let (_folder, mut bench) = searched("foo");
    let sorts = bench.act(|app| {
        app.toggle_view();
        [1, 1, 1].map(|column| {
            app.sort_table(column);
            app.tab().table.get().unwrap().sort()
        })
    });
    assert_eq!(sorts, [Some((1, false)), Some((1, true)), None]);
}
