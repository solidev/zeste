//! [`Limits`]: how large a table the application accepts.

use zeste_query::i18n::Language;

use crate::table::Table;

/// How large a table may be, for an input's check
/// (`#[input(validate = ..)]`): none of it applies to a table read from the
/// database, so that lowering one leaves what was written readable.
///
/// ```
/// use zeste::table::{Limits, Table};
///
/// fn small_enough(table: &Table) -> Result<(), String> {
///     Limits::new().rows(200).columns(10).text(2_000).check(table)
/// }
/// # assert!(small_enough(&Table::default()).is_ok());
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct Limits {
    rows: Option<usize>,
    columns: Option<usize>,
    text: Option<usize>,
}

impl Limits {
    /// No limit.
    pub const fn new() -> Limits {
        Limits {
            rows: None,
            columns: None,
            text: None,
        }
    }

    /// At most this many rows, the header's included.
    pub const fn rows(mut self, most: usize) -> Limits {
        self.rows = Some(most);
        self
    }

    /// At most this many columns.
    pub const fn columns(mut self, most: usize) -> Limits {
        self.columns = Some(most);
        self
    }

    /// At most this many characters in a cell, in each language.
    pub const fn text(mut self, most: usize) -> Limits {
        self.text = Some(most);
        self
    }

    /// The first limit `table` goes beyond, in a sentence.
    pub fn check<L: Language>(&self, table: &Table<L>) -> Result<(), String> {
        within(table.rows().len(), self.rows, "rows")?;
        within(table.width(), self.columns, "columns")?;
        let Some(most) = self.text else { return Ok(()) };
        for (row, cells) in table.rows().iter().enumerate() {
            for (col, cell) in cells.iter().enumerate() {
                if cell.texts().any(|text| text.chars().count() > most) {
                    let (row, col) = (row + 1, col + 1);
                    return Err(format!(
                        "Row {row}, column {col}: {most} characters at most."
                    ));
                }
            }
        }
        Ok(())
    }
}

fn within(count: usize, most: Option<usize>, what: &str) -> Result<(), String> {
    match most {
        Some(most) if count > most => Err(format!("{count} {what}: {most} at most.")),
        _ => Ok(()),
    }
}
