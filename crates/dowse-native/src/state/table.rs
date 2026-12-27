//! The table view of a tab's results: one row per matching line, sortable by
//! any column, and the exports and copies made from it.

use std::path::PathBuf;

use nsh_core::prelude::PropEnum;

use crate::entity::*;

use crate::state::app::SearchApp;
use dowse_core::app::format;
use dowse_core::engine::table::{ColumnKind, ExportFormat, ResultTable, TableRow};

/// How a tab shows its results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PropEnum)]
pub enum ResultsView {
    #[default]
    Snippets,
    Table,
}

/// The table's rows in their current order.
pub struct ResultsTable {
    table: ResultTable,
    /// Indexes into `table.rows`, as sorted.
    order: Vec<usize>,
    /// Indexes into `table.columns` shown, in order. Exports keep them all.
    shown: Vec<usize>,
    /// The shown column sorted by, and whether from the last down.
    sort: Option<(usize, bool)>,
}

impl ResultsTable {
    fn new(table: ResultTable) -> Self {
        let order = (0..table.rows.len()).collect();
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
        Self {
            table,
            order,
            shown,
            sort: None,
        }
    }

    /// The row shown at `index`.
    pub fn row(&self, index: usize) -> Option<&TableRow> {
        self.table.rows.get(*self.order.get(index)?)
    }

    /// The text of the cell shown at `row` and `column`.
    pub fn cell(&self, row: usize, column: usize) -> &str {
        let Some(&column) = self.shown.get(column) else {
            return "";
        };
        self.row(row)
            .and_then(|row| row.cells.get(column))
            .map_or("", String::as_str)
    }

    pub fn kind(&self, column: usize) -> ColumnKind {
        self.table.columns[self.shown[column]].kind
    }

    pub fn name(&self, column: usize) -> &str {
        &self.table.columns[self.shown[column]].name
    }

    pub fn column_count(&self) -> usize {
        self.shown.len()
    }

    pub fn row_count(&self) -> usize {
        self.order.len()
    }

    pub fn sort(&self) -> Option<(usize, bool)> {
        self.sort
    }

    /// Sort by the column shown at `column`: first ascending, then
    /// descending, then back in the results' own order.
    pub fn cycle_sort(&mut self, column: usize, cx: &mut Context<Self>) {
        self.sort = match self.sort {
            Some((sorted, false)) if sorted == column => Some((column, true)),
            Some((sorted, true)) if sorted == column => None,
            _ => Some((column, false)),
        };
        self.order = match self.sort {
            Some((column, descending)) => self.table.sorted(self.shown[column], descending),
            None => (0..self.table.rows.len()).collect(),
        };
        cx.notify();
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
    pub fn set_view(&mut self, view: ResultsView, cx: &mut Context<Self>) {
        self.tab_mut().view = view;
        if view == ResultsView::Table {
            self.ensure_table(cx);
        }
        cx.notify();
    }

    pub fn toggle_view(&mut self, cx: &mut Context<Self>) {
        let view = match self.tab().view {
            ResultsView::Snippets => ResultsView::Table,
            ResultsView::Table => ResultsView::Snippets,
        };
        self.set_view(view, cx);
    }

    /// The current tab's table, built from its results when first needed.
    pub fn ensure_table(&mut self, cx: &mut Context<Self>) -> Option<Entity<ResultsTable>> {
        let tab = &self.tabs[self.active_tab];
        if let Some(view) = &tab.table {
            return Some(view.clone());
        }
        let results = tab.results.as_ref()?;
        let table = ResultTable::new(&results.outcome.files, &results.visible, &results.matcher);
        let table = cx.new(|_| ResultsTable::new(table));
        self.tab_mut().table = Some(table.clone());
        Some(table)
    }

    /// Build the table when the current tab shows its results as one.
    pub fn show_table_if_wanted(&mut self, cx: &mut Context<Self>) {
        if self.tab().view == ResultsView::Table {
            self.ensure_table(cx);
        }
    }

    /// Preview the line of a row of the table, or open it in the editor.
    pub fn pick_row(&mut self, row: usize, open: bool, cx: &mut Context<Self>) {
        let Some(table) = self.tab().table.clone() else {
            return;
        };
        let Some((file, line)) = table.read(cx).row(row).map(|row| (row.file, row.line)) else {
            return;
        };
        let Some(file) = self
            .tab()
            .results
            .as_ref()
            .and_then(|results| results.outcome.files.get(file))
            .cloned()
        else {
            return;
        };
        if open {
            self.open_hit(&file.repo.root, &file.path, line, cx);
        } else {
            self.pick_hit(
                file.repo.clone(),
                file.path.clone(),
                file.language,
                line,
                cx,
            );
        }
    }

    /// The current tab's results as `format`, in the table's order, with the
    /// number of rows; `None` without results.
    fn export_text(
        &mut self,
        format: ExportFormat,
        cx: &mut Context<Self>,
    ) -> Option<(String, usize)> {
        let state = self.ensure_table(cx)?;
        let table = state.read(cx);
        Some((table.table.export(&table.order, format), table.order.len()))
    }

    pub fn copy_results(&mut self, format: ExportFormat, cx: &mut Context<Self>) {
        let Some((text, rows)) = self.export_text(format, cx) else {
            self.notify_info("Nothing to copy yet: search first.", cx);
            return;
        };
        crate::system::copy(text);
        self.notify_info(
            format!(
                "Copied {} as {}",
                format::plural(rows, "row", "rows"),
                format.label()
            ),
            cx,
        );
    }

    /// Ask where to save the results, then write them there. The file's
    /// extension picks the format; without one, `format`'s is added.
    pub fn export_results(&mut self, format: ExportFormat, cx: &mut Context<Self>) {
        if self.tab().results.is_none() {
            self.notify_info("Nothing to export yet: search first.", cx);
            return;
        }
        let directory = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir);
        let suggested = format!("dowse-results.{}", format.extension());
        cx.spawn(async move |this, cx| {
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
            this.update(cx, |this, cx| {
                let Some((text, rows)) = this.export_text(format, cx) else {
                    return;
                };
                let name = file
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match std::fs::write(&file, text) {
                    Ok(()) => this.notify_info(
                        format!("Exported {} to {name}", format::plural(rows, "row", "rows")),
                        cx,
                    ),
                    Err(error) => this.notify_error(format!("Could not write {name}: {error}"), cx),
                }
            })
            .ok();
        })
        .detach();
    }
}
