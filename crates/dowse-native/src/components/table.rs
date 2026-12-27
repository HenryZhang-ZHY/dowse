//! The results as a table: one row per matching line, sorted by any column.

use nsh_base::{
    DataTableAlign, DataTableClasses, DataTableColumn, DataTablePress, DataTableRows,
    DataTableSort, DataTableSortDirection, data_table,
};
use nsh_core::prelude::*;

use super::ui::{region, theme};
use super::{Win, WindowProps, of_window};
use crate::state::table::{ResultsTable, width};
use dowse_core::engine::table::ColumnKind;

fn key(column: usize) -> String {
    format!("c{column}")
}

fn columns(table: &ResultsTable) -> Vec<DataTableColumn> {
    (0..table.column_count())
        .map(|index| {
            let kind = table.kind(index);
            let mut column = DataTableColumn::default();
            column.key = key(index).into();
            column.title = Some(table.name(index).to_string().into());
            column.width = Some(px(width(kind)));
            column.sortable = true;
            if matches!(kind, ColumnKind::Line | ColumnKind::Column) {
                column.align = DataTableAlign::End;
            }
            column
        })
        .collect()
}

fn rows(table: &ResultsTable) -> DataTableRows {
    let count = table.row_count();
    (0..table.column_count()).fold(DataTableRows::new(count), |rows, column| {
        rows.texts(
            &key(column),
            (0..count).map(|row| table.cell(row, column).to_string()),
        )
    })
}

fn sort(table: &ResultsTable) -> Option<DataTableSort> {
    let (column, descending) = table.sort()?;
    let mut sort = DataTableSort::default();
    sort.key = key(column).into();
    sort.direction = if descending {
        DataTableSortDirection::Descending
    } else {
        DataTableSortDirection::Ascending
    };
    Some(sort)
}

/// The active tab's results as a table, a row for each matching line.
#[component]
pub fn MatchTable(props: WindowProps) -> impl IntoElement {
    of_window(props.window, |win| {
        view().flex_1().min_h_0().child(region(
            move || win.get(|app| app.tab().table.with(Option::is_some)),
            move |shown| shown.then(|| table(win)),
        ))
    })
}

fn table(win: Win) -> impl IntoElement {
    let table = move || win.get(|app| app.tab().table.get());
    let mut classes = DataTableClasses::default();
    classes.header = Some("border-b border-border bg-secondary".into());
    classes.header_cell = Some("px-2".into());
    classes.header_cell_sorted = Some("text-primary".into());
    classes.cell = Some("px-2".into());
    classes.row_odd = Some("bg-secondary/50".into());
    classes.row_hover = Some("bg-accent".into());
    view().flex_1().min_h_0().px_4().pb_3().child(
        data_table()
            .flex_1()
            .rounded(theme::RADIUS)
            .border_1()
            .border_color(theme::border())
            .overflow_hidden()
            .accessibility_label("Matching lines")
            .columns(move || table().as_ref().map(columns).unwrap_or_default())
            .data(move || table().as_ref().map_or_else(|| DataTableRows::new(0), rows))
            .sort(move || table().as_ref().and_then(sort))
            .row_height(px(28.))
            .font_size(px(13.))
            .stripe(true)
            .resizable_columns(true)
            .classes(classes)
            // The table's own order of steps: up, down, then as found.
            .on_sort_change(move |change: &Option<DataTableSort>| {
                win.act(|app| {
                    let column = match change {
                        Some(sort) => column_of(&sort.key),
                        None => app.tab().sort.get().map(|(column, _)| column),
                    };
                    if let Some(column) = column {
                        app.sort_table(column);
                    }
                });
            })
            .on_row_press(move |press: &DataTablePress| {
                let editor = if cfg!(target_os = "macos") {
                    press.platform
                } else {
                    press.control
                };
                let open = editor || press.clicks > 1;
                win.act(|app| app.pick_row(press.row as usize, open));
            }),
    )
}

fn column_of(key: &str) -> Option<usize> {
    key.strip_prefix('c')?.parse().ok()
}
