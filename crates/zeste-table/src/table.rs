//! [`Table`]: its grid, its header, its columns and its merges; how one is
//! made, and cut.

use zeste_query::i18n::Language;

use crate::cell::{Cell, OneLanguage};
use crate::check::{TableError, check};

/// A table a person composed: a full grid of cells, its first rows the
/// header, some cells merged. Always right: see [`TableError`].
///
/// `L` is the application's enum of languages (`#[derive(Languages)]`);
/// `Table` alone has one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table<L = OneLanguage> {
    pub(crate) head: usize,
    pub(crate) columns: Vec<Column>,
    pub(crate) rows: Vec<Vec<Cell<L>>>,
    pub(crate) merges: Vec<Merge>,
}

/// What is said of a column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    /// Where its texts stand; `None`: as the page does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// Its width, in hundredths of the table's: 1 to 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u8>,
}

/// Where a column's texts stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    /// On the left.
    Left,
    /// In the middle.
    Center,
    /// On the right.
    Right,
}

impl Align {
    /// Its name in the JSON.
    pub fn name(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
        }
    }
}

/// Cells shown as one: the first at `row` and `col` (from 0), which holds
/// the text; the others are in the grid, empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    /// Its first row, from 0.
    pub row: usize,
    /// Its first column, from 0.
    pub col: usize,
    /// How many rows it covers.
    pub rows: usize,
    /// How many columns it covers.
    pub cols: usize,
}

impl<L: Language> Table<L> {
    /// A table of these rows, without a header: of texts
    /// (`Vec<Vec<String>>`), or of [`Cell`]s. Every row has the same number
    /// of cells.
    pub fn from_rows<C: Into<Cell<L>>>(rows: Vec<Vec<C>>) -> Result<Table<L>, TableError> {
        let cells = |row: Vec<C>| row.into_iter().map(Into::into).collect();
        let table = Table {
            rows: rows.into_iter().map(cells).collect(),
            ..Table::default()
        };
        table.checked()
    }

    /// The same, its first `head` rows the header: 3 at most.
    pub fn with_head(self, head: usize) -> Result<Table<L>, TableError> {
        Table { head, ..self }.checked()
    }

    /// The same, its columns described: every one, or none.
    pub fn with_columns(self, columns: Vec<Column>) -> Result<Table<L>, TableError> {
        Table { columns, ..self }.checked()
    }

    /// The same, these cells merged.
    pub fn with_merges(self, merges: Vec<Merge>) -> Result<Table<L>, TableError> {
        Table { merges, ..self }.checked()
    }

    /// Itself, if it is right.
    pub(crate) fn checked(self) -> Result<Table<L>, TableError> {
        check(&self)?;
        Ok(self)
    }

    /// How many of the first rows are the header.
    pub fn head(&self) -> usize {
        self.head
    }

    /// Its columns; none when nothing is said of them.
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// Its rows, the header's first, each of [`Table::width`] cells.
    pub fn rows(&self) -> &[Vec<Cell<L>>] {
        &self.rows
    }

    /// Its merges.
    pub fn merges(&self) -> &[Merge] {
        &self.merges
    }

    /// How many cells a row has.
    pub fn width(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
    }

    /// The header, and the first `rows` rows of the body: the beginning of
    /// a long table. A merge that goes further is shortened.
    pub fn cut_after(&self, rows: usize) -> Table<L> {
        let kept = self.head.saturating_add(rows).min(self.rows.len());
        let shortened = |merge: &Merge| {
            let rows = merge.rows.min(kept.checked_sub(merge.row)?);
            (rows * merge.cols > 1).then_some(Merge { rows, ..*merge })
        };
        Table {
            head: self.head,
            columns: self.columns.clone(),
            rows: self.rows[..kept].to_vec(),
            merges: self.merges.iter().filter_map(shortened).collect(),
        }
    }
}

/// A table without a row.
impl<L> Default for Table<L> {
    fn default() -> Table<L> {
        Table {
            head: 0,
            columns: Vec::new(),
            rows: Vec::new(),
            merges: Vec::new(),
        }
    }
}
