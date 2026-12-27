use std::path::Path;

use crate::state::bench::Bench;
use crate::state::preview::PreviewState;

fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(folder.path().join(name), text).unwrap();
    }
    folder
}

fn search(bench: &mut Bench, folder: &Path, text: &'static str) {
    bench.add_folder(folder);
    bench.act(move |app| {
        app.tab().search_input.set(text);
        app.run_search(false);
    });
    bench.until("the search", |app| {
        !app.tab().searching.get() && app.tab().results.get().is_some()
    });
}

fn pick(bench: &mut Bench, path: &'static str, line: usize) {
    bench.act(move |app| {
        let results = app.tab().results.get().unwrap();
        let file = (0..results.visible.len())
            .filter_map(|index| results.file(index))
            .find(|file| file.path == path)
            .unwrap();
        app.pick_hit(file.into(), line);
    });
    loaded(bench);
}

fn loaded(bench: &mut Bench) {
    bench.until("the preview", |app| {
        let preview = app.tab().preview;
        preview.file.get().is_some() && preview.state.get() != PreviewState::Loading
    });
}

fn step(bench: &mut Bench, forward: bool) {
    bench.act(move |app| app.step_match(forward));
    loaded(bench);
}

fn place(bench: &mut Bench) -> (String, usize, usize) {
    bench.act(|app| {
        let preview = app.tab().preview;
        let (path, offset) = (preview.file.get().unwrap().path, preview.current_offset());
        (path, preview.current_line(), offset)
    })
}

#[test]
fn a_picked_line_puts_the_cursor_on_its_match() {
    let folder = folder(&[("a.txt", "one\n  needle\n")]);
    let mut bench = Bench::start();
    search(&mut bench, folder.path(), "needle");
    pick(&mut bench, "a.txt", 2);
    assert_eq!(place(&mut bench), ("a.txt".into(), 2, 6));
}

#[test]
fn stepping_visits_every_match_of_a_line_then_the_next_line() {
    let folder = folder(&[("a.txt", "needle needle\n\tneedle\n")]);
    let mut bench = Bench::start();
    search(&mut bench, folder.path(), "needle");
    pick(&mut bench, "a.txt", 1);
    let mut offsets = vec![place(&mut bench).2];
    for _ in 0..2 {
        step(&mut bench, true);
        offsets.push(place(&mut bench).2);
    }
    assert_eq!(offsets, [0, 7, 15]);

    step(&mut bench, false);
    assert_eq!(place(&mut bench), ("a.txt".into(), 1, 7));
}

#[test]
fn stepping_past_a_file_enters_the_next_at_its_near_edge_and_wraps_around() {
    let folder = folder(&[
        ("a.txt", "foo\nfoo\n"),
        ("b.txt", "start foo foo\nlast foo\n"),
    ]);
    let mut bench = Bench::start();
    search(&mut bench, folder.path(), "foo");
    pick(&mut bench, "a.txt", 2);
    step(&mut bench, true);
    assert_eq!(place(&mut bench), ("b.txt".into(), 1, 6));
    step(&mut bench, false);
    assert_eq!(place(&mut bench), ("a.txt".into(), 2, 4));

    pick(&mut bench, "a.txt", 1);
    step(&mut bench, false);
    assert_eq!(place(&mut bench), ("b.txt".into(), 2, 19));
    step(&mut bench, true);
    assert_eq!(place(&mut bench), ("a.txt".into(), 1, 0));
}

#[test]
fn stepping_goes_on_from_where_the_user_put_the_cursor() {
    let folder = folder(&[("a.txt", "foo\nfoo\nfoo\n")]);
    let mut bench = Bench::start();
    search(&mut bench, folder.path(), "foo");
    pick(&mut bench, "a.txt", 1);
    bench.act(|app| app.tab().preview.cursor_moved(5));
    step(&mut bench, true);
    assert_eq!(place(&mut bench), ("a.txt".into(), 3, 8));
}

fn reload(bench: &mut Bench) {
    bench.act(|app| app.tab().load_preview());
}

#[test]
fn a_file_cut_short_keeps_the_cursor_inside_it() {
    let folder = folder(&[("a.txt", "one\ntwo\nfoo\n")]);
    let mut bench = Bench::start();
    search(&mut bench, folder.path(), "foo");
    pick(&mut bench, "a.txt", 3);
    std::fs::write(folder.path().join("a.txt"), "changed").unwrap();
    reload(&mut bench);
    bench.until("the changed file", |app| {
        let preview = app.tab().preview;
        preview
            .loaded()
            .is_some_and(|file| file.text.contains("changed"))
    });
    let (_, line, offset) = place(&mut bench);
    assert_eq!(line, 1);
    assert!(offset <= "changed".len());
}

#[test]
fn searching_for_something_else_marks_the_file_without_moving_the_cursor() {
    let folder = folder(&[("a.txt", "foo bar\nfoo bar\n")]);
    let mut bench = Bench::start();
    search(&mut bench, folder.path(), "foo");
    pick(&mut bench, "a.txt", 2);
    let (before, reveals) = (place(&mut bench), reveals(&mut bench));

    bench.act(|app| {
        app.tab().search_input.set("bar");
        app.run_search(false);
    });
    bench.until("the new marks", |app| {
        let preview = app.tab().preview;
        preview
            .loaded()
            .is_some_and(|file| file.matches[..] == [4, 12])
    });
    assert_eq!(place(&mut bench), before);
    assert_eq!(self::reveals(&mut bench), reveals);
}

fn reveals(bench: &mut Bench) -> u64 {
    bench.act(|app| app.tab().preview.reveals())
}

#[test]
fn hiding_the_preview_keeps_its_file_and_closing_it_does_not() {
    let folder = folder(&[("a.txt", "foo\n")]);
    let mut bench = Bench::start();
    search(&mut bench, folder.path(), "foo");
    pick(&mut bench, "a.txt", 1);
    let shown = |bench: &mut Bench| {
        bench.act(|app| {
            (
                app.tab().preview_open.get(),
                app.tab().preview.file.get().is_some(),
            )
        })
    };
    bench.act(|app| app.toggle_preview());
    assert_eq!(shown(&mut bench), (false, true));
    bench.act(|app| app.toggle_preview());
    assert_eq!(shown(&mut bench), (true, true));
    bench.act(|app| app.close_preview());
    assert_eq!(shown(&mut bench), (false, false));
}

#[test]
fn a_file_that_went_away_says_so() {
    let folder = folder(&[("a.txt", "foo\n")]);
    let mut bench = Bench::start();
    search(&mut bench, folder.path(), "foo");
    std::fs::remove_file(folder.path().join("a.txt")).unwrap();
    pick(&mut bench, "a.txt", 1);
    assert!(bench.act(|app| {
        let preview = app.tab().preview;
        matches!(preview.state.get(), PreviewState::Failed(_))
    }));
}
