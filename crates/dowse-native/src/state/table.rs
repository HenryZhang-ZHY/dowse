//! The table view of a tab's results: one row per matching line, sortable by
//! any column, and the exports and copies made from it.

use std::path::PathBuf;
use std::rc::Rc;

use nsh_core::prelude::PropEnum;

use crate::state::app::SearchApp;
use crate::state::tabs::Results;
use crate::state::work::act;
use dowse_core::app::format;
use dowse_core::engine::table::{ColumnKind, ExportFormat, ResultTable, TableRow};

/// How a tab shows its results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum ResultsView {
    #[default]
    Snippets,
    Table,
}

/// The shown column sorted by, and whether from the last down.
pub type Sort = (usize, bool);

/// Results as rows, in the results' own order.
pub struct Rows {
    table: ResultTable,
    /// Indexes into `table.columns` shown, in order. Exports keep them all.
    shown: Vec<usize>,
}

/// The same only as themselves.
impl PartialEq for Rows {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Rows {
    pub fn new(results: &Results) -> Self {
        let table = ResultTable::new(
            &results.outcome().files,
            &results.visible,
            &results.found.matcher,
        );
        // With every row from one repository, its name and branch say nothing.
        let single_repository = table
            .columns
            .iter()
            .position(|column| column.kind == ColumnKind::Repository)
            .is_some_and(|repository| {
                let mut names = table.rows.iter().map(|row| &row.cells[repository]);
                names
                    .next()
                    .is_none_or(|first| names.all(|name| name == first))
            });
        let shown = (0..table.columns.len())
            .filter(|&index| {
                let kind = table.columns[index].kind;
                !(single_repository && matches!(kind, ColumnKind::Repository | ColumnKind::Branch))
            })
            .collect();
        Self { table, shown }
    }
}

/// The table's rows as sorted.
#[derive(Clone, PartialEq)]
pub struct ResultsTable {
    rows: Rc<Rows>,
    /// Indexes into `rows.table.rows`.
    order: Rc<Vec<usize>>,
    sort: Option<Sort>,
}

impl ResultsTable {
    pub fn new(rows: Rc<Rows>, sort: Option<Sort>) -> Self {
        let order = match sort {
            Some((column, descending)) => rows.table.sorted(rows.shown[column], descending),
            None => (0..rows.table.rows.len()).collect(),
        };
        Self {
            rows,
            order: Rc::new(order),
            sort,
        }
    }

    /// The row shown at `index`.
    pub fn row(&self, index: usize) -> Option<&TableRow> {
        self.rows.table.rows.get(*self.order.get(index)?)
    }

    /// The text of the cell shown at `row` and `column`.
    pub fn cell(&self, row: usize, column: usize) -> &str {
        let Some(&column) = self.rows.shown.get(column) else {
            return "";
        };
        self.row(row)
            .and_then(|row| row.cells.get(column))
            .map_or("", String::as_str)
    }

    pub fn kind(&self, column: usize) -> ColumnKind {
        self.rows.table.columns[self.rows.shown[column]].kind
    }

    pub fn name(&self, column: usize) -> &str {
        &self.rows.table.columns[self.rows.shown[column]].name
    }

    pub fn column_count(&self) -> usize {
        self.rows.shown.len()
    }

    pub fn row_count(&self) -> usize {
        self.order.len()
    }

    pub fn sort(&self) -> Option<Sort> {
        self.sort
    }
}

/// The order after `sort` when the column shown at `column` is picked: first
/// ascending, then descending, then back in the results' own order.
fn next_sort(sort: Option<Sort>, column: usize) -> Option<Sort> {
    match sort {
        Some((sorted, false)) if sorted == column => Some((column, true)),
        Some((sorted, true)) if sorted == column => None,
        _ => Some((column, false)),
    }
}

/// How wide a column of `kind` starts.
pub fn width(kind: ColumnKind) -> f32 {
    match kind {
        ColumnKind::Repository => 140.,
        ColumnKind::Branch => 110.,
        ColumnKind::Path => 320.,
        ColumnKind::Line | ColumnKind::Column => 72.,
        ColumnKind::Language => 100.,
        ColumnKind::Match => 180.,
        ColumnKind::Group(_) => 150.,
        ColumnKind::Text => 640.,
    }
}

impl SearchApp {
    pub fn set_view(self, view: ResultsView) {
        self.tab().view.set(view);
    }

    pub fn toggle_view(self) {
        self.set_view(match self.tab().view.get() {
            ResultsView::Snippets => ResultsView::Table,
            ResultsView::Table => ResultsView::Snippets,
        });
    }

    /// Sort the table by the column shown at `column`, or the other way, or
    /// no more.
    pub fn sort_table(self, column: usize) {
        self.tab()
            .sort
            .update(|sort| *sort = next_sort(*sort, column));
    }

    /// Preview the line of a row of the table, or open it in the editor.
    pub fn pick_row(self, row: usize, open: bool) {
        let tab = self.tab();
        let (Some(table), Some(results)) = (tab.table.get(), tab.results.get()) else {
            return;
        };
        let Some(row) = table.row(row) else {
            return;
        };
        let Some(file) = results.outcome().files.get(row.file) else {
            return;
        };
        if open {
            self.open_hit(&file.repo.root, &file.path, row.line);
        } else {
            self.pick_hit(file.into(), row.line);
        }
    }

    /// The current tab's results as `format`, in the table's order, with the
    /// number of rows; `None` without results.
    fn export_text(self, format: ExportFormat) -> Option<(String, usize)> {
        let tab = self.tab();
        let results = tab.results.get()?;
        let table = tab
            .table
            .get()
            .unwrap_or_else(|| ResultsTable::new(Rc::new(Rows::new(&results)), tab.sort.get()));
        Some((
            table.rows.table.export(&table.order, format),
            table.row_count(),
        ))
    }

    pub fn copy_results(self, format: ExportFormat) {
        let Some((text, rows)) = self.export_text(format) else {
            self.notify_info("Nothing to copy yet: search first.");
            return;
        };
        crate::system::copy(text);
        self.notify_info(format!(
            "Copied {} as {}",
            format::plural(rows, "row", "rows"),
            format.label()
        ));
    }

    /// Ask where to save the results, then write them there. The file's
    /// extension picks the format; without one, `format`'s is added.
    pub fn export_results(self, format: ExportFormat) {
        if self.tab().results.with(Option::is_none) {
            self.notify_info("Nothing to export yet: search first.");
            return;
        }
        let directory = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir);
        let suggested = format!("dowse-results.{}", format.extension());
        self.spawn(async move {
            let picked = crate::system::pick_new_file(&directory, &suggested).await;
            let Some(file) = picked else {
                return;
            };
            let (file, format) = match file.extension() {
                Some(_) => {
                    let format = ExportFormat::for_path(&file);
                    (file, format)
                }
                None => {
                    let mut named = file.into_os_string();
                    named.push(format!(".{}", format.extension()));
                    (PathBuf::from(named), format)
                }
            };
            act(|| {
                let Some((text, rows)) = self.export_text(format) else {
                    return;
                };
                let name = file
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match std::fs::write(&file, text) {
                    Ok(()) => self.notify_info(format!(
                        "Exported {} to {name}",
                        format::plural(rows, "row", "rows")
                    )),
                    Err(error) => self.notify_error(format!("Could not write {name}: {error}")),
                }
            });
        });
    }
}
