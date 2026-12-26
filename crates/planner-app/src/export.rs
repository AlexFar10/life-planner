//! Excel export: one plain sheet per screen (a header row, fixed columns, text only, no formulas).
//! The rows are built from what the screens already hold; the file is written where the user picks.

use std::path::Path;

use planner_core::{format_amount, Activity, LinkKind, Note, Task, Trip};
use rust_xlsxwriter::{Format, Workbook};

use crate::catalog::Catalog;
use crate::i18n::tr;
use crate::report_view::category_label;

/// What the user can export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    Notes,
    Tasks,
    Trips,
    Activities,
}

impl ExportKind {
    /// The suggested file name.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Notes => tr("export.file_notes"),
            Self::Tasks => tr("export.file_tasks"),
            Self::Trips => tr("export.file_trips"),
            Self::Activities => tr("export.file_activities"),
        }
    }
}

/// A header row and text rows; every row has as many cells as there are headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn names(catalog: &Catalog, ids: &[String]) -> String {
    ids.iter().map(|i| catalog.breadcrumb(i)).collect::<Vec<_>>().join("; ")
}

fn head(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|s| s.to_string()).collect()
}

fn day(d: Option<chrono::NaiveDate>) -> String {
    d.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

pub fn notes_sheet(notes: &[Note], catalog: &Catalog) -> Sheet {
    let rows = notes
        .iter()
        .map(|n| {
            let ideas: Vec<String> = n
                .links
                .iter()
                .filter(|l| l.target_kind == LinkKind::Idea)
                .map(|l| l.target_id.clone())
                .collect();
            vec![
                n.title.clone(),
                n.labels.join(", "),
                day(Some(n.date)),
                n.body.clone(),
                n.report_category.map(category_label).unwrap_or_default().to_string(),
                names(catalog, &ideas),
            ]
        })
        .collect();
    Sheet {
        name: tr("tab.notes").to_string(),
        headers: head(&[
            tr("export.col_title"),
            tr("note.labels"),
            tr("export.col_date"),
            tr("notes.field_body"),
            tr("report.field"),
            tr("export.col_ideas"),
        ]),
        rows,
    }
}

pub fn tasks_sheet(tasks: &[Task], catalog: &Catalog) -> Sheet {
    let rows = tasks
        .iter()
        .map(|t| {
            vec![
                t.title.clone(),
                t.description.clone(),
                crate::tasks_view::priority_label(t.priority).to_string(),
                day(t.due_date),
                t.done_at
                    .as_deref()
                    .and_then(crate::dates::date_of_timestamp)
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .unwrap_or_default(),
                t.report_category.map(category_label).unwrap_or_default().to_string(),
                names(catalog, &t.idea_ids),
            ]
        })
        .collect();
    Sheet {
        name: tr("export.sheet_tasks").to_string(),
        headers: head(&[
            tr("export.col_title"),
            tr("tasks.field_description"),
            tr("tasks.priority_label"),
            tr("tasks.field_due"),
            tr("export.col_done_on"),
            tr("report.field"),
            tr("export.col_ideas"),
        ]),
        rows,
    }
}

pub fn trips_sheet(trips: &[Trip]) -> Sheet {
    let rows = trips
        .iter()
        .map(|t| {
            let costs = t
                .costs
                .iter()
                .map(|c| format!("{} {} {}", c.label, format_amount(c.amount_minor), c.currency))
                .collect::<Vec<_>>()
                .join("; ");
            let prep_done = t.preps.iter().filter(|p| p.done).count();
            vec![
                t.title.clone(),
                day(t.start_date),
                day(t.end_date),
                day(t.deadline_date),
                t.deadline_label.clone(),
                t.report_category.map(category_label).unwrap_or_default().to_string(),
                costs,
                if t.preps.is_empty() {
                    String::new()
                } else {
                    format!("{prep_done}/{}", t.preps.len())
                },
            ]
        })
        .collect();
    Sheet {
        name: tr("export.sheet_trips").to_string(),
        headers: head(&[
            tr("export.col_title"),
            tr("trips.field_start"),
            tr("trips.field_end"),
            tr("trips.field_deadline"),
            tr("trips.field_deadline_label"),
            tr("report.field"),
            tr("export.col_costs"),
            tr("export.col_prep"),
        ]),
        rows,
    }
}

pub fn activities_sheet(list: &[Activity]) -> Sheet {
    let rows = list
        .iter()
        .map(|a| {
            vec![
                day(Some(a.date)),
                if a.category.is_scientific() {
                    tr("activities.scientific")
                } else {
                    tr("activities.other")
                }
                .to_string(),
                category_label(a.category).to_string(),
                match a.kind {
                    planner_core::ActivityKind::Task => tr("activities.kind_task"),
                    planner_core::ActivityKind::Note => tr("activities.kind_note"),
                    planner_core::ActivityKind::Trip => tr("activities.kind_trip"),
                }
                .to_string(),
                a.title.clone(),
            ]
        })
        .collect();
    Sheet {
        name: tr("activities.title").to_string(),
        headers: head(&[
            tr("export.col_date"),
            tr("export.col_group"),
            tr("report.field"),
            tr("export.col_kind"),
            tr("export.col_title"),
        ]),
        rows,
    }
}

/// Writes the sheet as a plain .xlsx file: bold header row kept in view, text cells only.
pub fn write_xlsx(path: &Path, sheet: &Sheet) -> Result<(), String> {
    let mut book = Workbook::new();
    let ws = book.add_worksheet();
    // Excel sheet names are at most 31 characters and may not hold some characters.
    let name: String = sheet
        .name
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
        .take(31)
        .collect();
    ws.set_name(name).map_err(|e| e.to_string())?;
    let bold = Format::new().set_bold();
    for (col, h) in sheet.headers.iter().enumerate() {
        ws.write_string_with_format(0, col as u16, h, &bold)
            .map_err(|e| e.to_string())?;
    }
    for (r, row) in sheet.rows.iter().enumerate() {
        for (col, cell) in row.iter().enumerate() {
            ws.write_string(r as u32 + 1, col as u16, cell)
                .map_err(|e| e.to_string())?;
        }
    }
    ws.set_freeze_panes(1, 0).map_err(|e| e.to_string())?;
    // Column width from the longest line in the column, kept between 10 and 60 characters.
    for (col, h) in sheet.headers.iter().enumerate() {
        let longest = sheet
            .rows
            .iter()
            .filter_map(|r| r.get(col))
            .flat_map(|c| c.lines().map(|l| l.chars().count()))
            .chain(std::iter::once(h.chars().count()))
            .max()
            .unwrap_or(10);
        let width = (longest as f64 + 2.0).clamp(10.0, 60.0);
        ws.set_column_width(col as u16, width).map_err(|e| e.to_string())?;
    }
    book.save(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use planner_core::ReportCategory;

    #[test]
    fn a_sheet_becomes_a_real_xlsx_file() {
        let sheet = Sheet {
            name: "Note: test/1".into(),
            headers: vec!["Titlu".into(), "An".into()],
            rows: vec![vec!["=SUM(A1)".into(), "2024".into()]],
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.xlsx");
        write_xlsx(&path, &sheet).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..2], b"PK", "an xlsx file is a zip");
        assert!(bytes.len() > 500);
    }

    #[test]
    fn activities_rows_follow_the_headers() {
        let list = vec![Activity {
            kind: planner_core::ActivityKind::Trip,
            id: "t".into(),
            title: "Conferință".into(),
            date: chrono::NaiveDate::from_ymd_opt(2026, 3, 20).unwrap(),
            category: ReportCategory::Conference,
        }];
        let sheet = activities_sheet(&list);
        assert_eq!(sheet.rows[0].len(), sheet.headers.len());
        assert_eq!(sheet.rows[0][0], "2026-03-20");
        assert_eq!(sheet.rows[0][1], tr("activities.scientific"));
    }
}
