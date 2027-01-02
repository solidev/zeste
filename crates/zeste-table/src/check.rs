//! What makes a table right ([`check`]), what is refused
//! ([`TableError`]), and where the merges stand ([`Cover`]).

use std::fmt;

use zeste_query::i18n::Language;

use crate::table::{Merge, Table};

/// The most header rows a table has.
pub(crate) const MOST_HEAD: usize = 3;

/// Why a table is refused. Rows and columns are counted from 0, as in the
/// JSON; its text counts them from 1, as people do.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TableError {
    /// A row has not as many cells as the first.
    RowLength {
        /// The row.
        row: usize,
        /// How many cells it has.
        cells: usize,
        /// How many the first has.
        expected: usize,
    },
    /// The columns described are not as many as a row's cells.
    Columns {
        /// How many are described.
        described: usize,
        /// How many cells a row has.
        cells: usize,
    },
    /// A width that is not 1 to 100.
    Width {
        /// The column.
        col: usize,
    },
    /// More than 3 header rows.
    HeadTooTall {
        /// How many there are.
        head: usize,
    },
    /// More header rows than rows.
    HeadBeyondRows {
        /// How many header rows there are.
        head: usize,
        /// How many rows.
        rows: usize,
    },
    /// A merge of no cell, or of one.
    MergeOfOne(Merge),
    /// A merge that goes out of the grid.
    MergeOutside(Merge),
    /// A merge that begins in the header and ends in the body: HTML cannot
    /// show it.
    MergeLeavesHead(Merge),
    /// A cell two merges cover.
    Overlap {
        /// Its row.
        row: usize,
        /// Its column.
        col: usize,
    },
    /// A text in a cell that a merge hides.
    HiddenText {
        /// Its row.
        row: usize,
        /// Its column.
        col: usize,
    },
}

impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // A merge that leaves the table may be anywhere.
        let at = |m: &Merge| {
            let (row, col) = (m.row.saturating_add(1), m.col.saturating_add(1));
            format!("The merge at row {row}, column {col}")
        };
        match self {
            TableError::RowLength {
                row,
                cells,
                expected,
            } => write!(
                f,
                "The first row has {expected} cells, row {} has {cells}.",
                row + 1
            ),
            TableError::Columns { described, cells } => write!(
                f,
                "The rows have {cells} cells, the columns described are {described}."
            ),
            TableError::Width { col } => {
                write!(f, "Column {}: a width is 1 to 100.", col + 1)
            }
            TableError::HeadTooTall { head } => {
                write!(f, "{head} header rows: {MOST_HEAD} at most.")
            }
            TableError::HeadBeyondRows { head, rows } => {
                write!(f, "{head} header rows, {rows} in all.")
            }
            TableError::MergeOfOne(m) => write!(f, "{} covers less than two cells.", at(m)),
            TableError::MergeOutside(m) => write!(f, "{} leaves the table.", at(m)),
            TableError::MergeLeavesHead(m) => write!(f, "{} leaves the header.", at(m)),
            TableError::Overlap { row, col } => {
                write!(f, "Two merges cover row {}, column {}.", row + 1, col + 1)
            }
            TableError::HiddenText { row, col } => write!(
                f,
                "Row {}, column {} is hidden by a merge and holds a text.",
                row + 1,
                col + 1
            ),
        }
    }
}

impl std::error::Error for TableError {}

/// The first mistake of `table`.
pub(crate) fn check<L: Language>(table: &Table<L>) -> Result<(), TableError> {
    grid(table)?;
    for merge in &table.merges {
        placed(table, merge)?;
    }
    let cover = Cover::of(table)?;
    for (row, cells) in table.rows.iter().enumerate() {
        for (col, cell) in cells.iter().enumerate() {
            if cover.at(row, col) == Place::Hidden && !cell.is_empty() {
                return Err(TableError::HiddenText { row, col });
            }
        }
    }
    Ok(())
}

/// The rows' lengths, the columns, the header.
fn grid<L: Language>(table: &Table<L>) -> Result<(), TableError> {
    let (head, rows, expected) = (table.head, table.rows.len(), table.width());
    let other = |(_, row): &(usize, &Vec<_>)| row.len() != expected;
    if let Some((row, cells)) = table.rows.iter().enumerate().find(other) {
        let cells = cells.len();
        return Err(TableError::RowLength {
            row,
            cells,
            expected,
        });
    }
    let described = table.columns.len();
    if described != 0 && described != expected {
        let cells = expected;
        return Err(TableError::Columns { described, cells });
    }
    let wrong = |width: Option<u8>| width.is_some_and(|w| !(1..=100).contains(&w));
    if let Some(col) = table.columns.iter().position(|c| wrong(c.width)) {
        return Err(TableError::Width { col });
    }
    if head > MOST_HEAD {
        return Err(TableError::HeadTooTall { head });
    }
    if head > rows {
        return Err(TableError::HeadBeyondRows { head, rows });
    }
    Ok(())
}

/// `merge` covers two cells at least, in the grid, on one side of the
/// header's end.
fn placed<L: Language>(table: &Table<L>, merge: &Merge) -> Result<(), TableError> {
    if merge.rows == 0 || merge.cols == 0 || (merge.rows == 1 && merge.cols == 1) {
        return Err(TableError::MergeOfOne(*merge));
    }
    let fits = |from: usize, count: usize, all: usize| {
        from.checked_add(count).is_some_and(|end| end <= all)
    };
    if !fits(merge.row, merge.rows, table.rows.len()) || !fits(merge.col, merge.cols, table.width())
    {
        return Err(TableError::MergeOutside(*merge));
    }
    if merge.row < table.head && merge.row + merge.rows > table.head {
        return Err(TableError::MergeLeavesHead(*merge));
    }
    Ok(())
}

/// What the merges make of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// It is shown alone.
    Alone,
    /// It is a merge's first cell, shown over `rows` and `cols`.
    First {
        /// The rows it is shown over.
        rows: usize,
        /// The columns.
        cols: usize,
    },
    /// A merge covers it: it is not shown.
    Hidden,
}

/// Every cell's [`Place`].
pub(crate) struct Cover {
    width: usize,
    places: Vec<Place>,
}

impl Cover {
    /// That of `table`, whose merges are in its grid. Each cell is written
    /// once: it ends at the first one that two merges cover.
    pub(crate) fn of<L: Language>(table: &Table<L>) -> Result<Cover, TableError> {
        let width = table.width();
        let mut places = vec![Place::Alone; width * table.rows.len()];
        for m in &table.merges {
            for row in m.row..m.row + m.rows {
                for col in m.col..m.col + m.cols {
                    let place = &mut places[row * width + col];
                    if *place != Place::Alone {
                        return Err(TableError::Overlap { row, col });
                    }
                    *place = Place::Hidden;
                }
            }
            let (rows, cols) = (m.rows, m.cols);
            places[m.row * width + m.col] = Place::First { rows, cols };
        }
        Ok(Cover { width, places })
    }

    /// The place of a table already checked.
    pub(crate) fn of_right<L: Language>(table: &Table<L>) -> Cover {
        // A `Table` is checked as it is made: its merges do not overlap.
        Cover::of(table).unwrap_or(Cover {
            width: table.width(),
            places: vec![Place::Alone; table.width() * table.rows.len()],
        })
    }

    /// That of the cell at `row` and `col`.
    pub(crate) fn at(&self, row: usize, col: usize) -> Place {
        self.places[row * self.width + col]
    }
}
