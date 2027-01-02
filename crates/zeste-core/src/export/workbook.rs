//! A workbook: its sheets one after the other, each with its header, its
//! rows and its last row apart ([`Xlsx::workbook`]).

use std::collections::HashSet;

use rust_xlsxwriter::{Workbook, Worksheet};

use super::{FOOTER, Xlsx, e, write_cell};
use crate::api::ApiError;
use crate::api::export::{Cell, Sheet};

impl Xlsx {
    /// A workbook of these sheets, in their order, as the file's bytes: for
    /// a job or an action of the application's own, where `?format=xlsx`
    /// gives a list as one sheet. Each has its name, as Excel takes it (31
    /// characters, without `[]:*?/\`).
    ///
    /// # Errors
    ///
    /// Without a sheet, when two have one name (Excel reads them without
    /// case), or when one is past what Excel holds (1,048,576 rows).
    pub fn workbook(&self, sheets: &[Sheet]) -> Result<Vec<u8>, ApiError> {
        self.written(sheets)
            .map_err(|why| ApiError::Internal(format!("writing a workbook: {why}")))
    }

    /// The same, its error in words.
    pub(super) fn written(&self, sheets: &[Sheet]) -> Result<Vec<u8>, String> {
        if sheets.is_empty() {
            return Err("it has no sheet, Excel wants one at least".to_owned());
        }
        let mut workbook = Workbook::new();
        let mut names = HashSet::new();
        for sheet in sheets {
            let name = sheet_name(&sheet.name);
            if !names.insert(name.to_lowercase()) {
                return Err(format!("two of its sheets are named `{name}`"));
            }
            // Rows are written in order: a large export stays small in memory.
            let worksheet = workbook.add_worksheet_with_constant_memory().map_err(e)?;
            worksheet.set_name(name).map_err(e)?;
            self.sheet(worksheet, sheet)?;
        }
        workbook.save_to_buffer().map_err(e)
    }

    /// One sheet: its header, frozen and filtered, its rows, its last row.
    fn sheet(&self, worksheet: &mut Worksheet, sheet: &Sheet) -> Result<(), String> {
        self.headers(worksheet, sheet)?;
        self.rows(worksheet, sheet)?;
        self.footer(worksheet, sheet)?;
        if !sheet.columns.is_empty() {
            let (rows, last) = (sheet.rows.len() as u32, sheet.columns.len() as u16 - 1);
            worksheet.set_freeze_panes(1, 0).map_err(e)?;
            worksheet.autofilter(0, 0, rows, last).map_err(e)?;
        }
        Ok(())
    }

    /// The last row, one line below the others: sorting or filtering them
    /// leaves it where it is. In the style `footer`, a number as its column
    /// shows its own.
    fn footer(&self, worksheet: &mut Worksheet, sheet: &Sheet) -> Result<(), String> {
        let line = sheet.rows.len() as u32 + 2;
        for (col, cell) in sheet.footer.iter().enumerate() {
            let column = sheet.columns.get(col);
            let style = column.and_then(|column| self.styles.get(column.style.as_deref()?));
            let shown = style.and_then(|style| style.number_format.as_deref());
            let look = self.look(Some(FOOTER), shown.or(self.kind(cell).1));
            let written = !matches!(cell, Cell::Empty);
            write_cell(worksheet, (line, col as u16), cell, &look, written)?;
        }
        Ok(())
    }
}

/// What Excel accepts as a sheet's name: 31 characters, none of `[]:*?/\`.
fn sheet_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if "[]:*?/\\".contains(c) { '_' } else { c })
        .take(31)
        .collect();
    match name.trim().is_empty() {
        true => "Sheet1".to_owned(),
        false => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Sheet {
        Sheet {
            name: name.to_owned(),
            ..Sheet::default()
        }
    }

    fn refused(sheets: &[Sheet]) -> String {
        Xlsx::new().workbook(sheets).unwrap_err().to_string()
    }

    #[test]
    fn names_as_excel_takes_them() {
        assert_eq!(sheet_name("Stations: [all]"), "Stations_ _all_");
        assert_eq!(sheet_name(&"x".repeat(40)).len(), 31);
    }

    #[test]
    fn a_workbook_has_sheets_of_different_names() {
        assert!(refused(&[]).contains("it has no sheet"));
        let twice = refused(&[named("Bills"), named("bills")]);
        assert!(
            twice.contains("two of its sheets are named `bills`"),
            "{twice}"
        );
        // Alike once cut at 31 characters.
        let long = "x".repeat(31);
        assert!(refused(&[named(&long), named(&format!("{long}y"))]).contains("two of"));
        assert!(
            Xlsx::new()
                .workbook(&[named("Bills"), named("Money")])
                .is_ok()
        );
    }
}
