//! How the rows of a bulk write are cut into statements: the rows that
//! give the same columns together (a behaviour may set a column of some
//! rows only), each group in batches of at most [`ROWS`] rows or about
//! [`BYTES`] of parameters, whichever comes first.

use std::ops::Range;

use zeste_query::query::size_of;
use zeste_query::{Expr, PathRef};

/// The most rows of one statement.
const ROWS: usize = 10_000;
/// About the most bytes of parameters of one statement.
const BYTES: usize = 32 << 20;

/// The statements of these rows (each its values, column by column):
/// grouped by the columns they give, cut by rows and bytes; each the
/// rows' indexes.
pub(super) fn statements<'a>(rows: impl Iterator<Item = &'a [(PathRef, Expr)]>) -> Vec<Vec<usize>> {
    let (names, sizes): (Vec<Vec<&'static str>>, Vec<usize>) = rows
        .map(|row| (row.iter().map(|(c, _)| c.col).collect(), size(row)))
        .unzip();
    let mut out = Vec::new();
    for group in groups(&names) {
        let group_sizes: Vec<usize> = group.iter().map(|&i| sizes[i]).collect();
        for range in cut(&group_sizes, ROWS, BYTES) {
            out.push(group[range].to_vec());
        }
    }
    out
}

/// About the bytes a row's values take as parameters; an expression
/// (a behaviour's `now()`) is not sent.
fn size(row: &[(PathRef, Expr)]) -> usize {
    row.iter()
        .map(|(_, e)| match e {
            Expr::Lit(value) => size_of(value),
            _ => 16,
        })
        .sum()
}

/// The rows by the columns they give, in the order each set of columns
/// first comes: the indexes of the rows of each.
pub(super) fn groups(columns: &[Vec<&'static str>]) -> Vec<Vec<usize>> {
    let mut groups: Vec<(&Vec<&'static str>, Vec<usize>)> = Vec::new();
    for (at, names) in columns.iter().enumerate() {
        match groups.iter_mut().find(|(n, _)| *n == names) {
            Some((_, rows)) => rows.push(at),
            None => groups.push((names, vec![at])),
        }
    }
    groups.into_iter().map(|(_, rows)| rows).collect()
}

/// Consecutive ranges of rows, each at most `rows` long and, but for a
/// row larger alone, at most `bytes` of `sizes`.
pub(super) fn cut(sizes: &[usize], rows: usize, bytes: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let (mut start, mut total) = (0, 0);
    for (at, size) in sizes.iter().enumerate() {
        let full = at - start == rows || (at > start && total + size > bytes);
        if full {
            out.push(start..at);
            (start, total) = (at, 0);
        }
        total += size;
    }
    if start < sizes.len() {
        out.push(start..sizes.len());
    }
    out
}

#[cfg(test)]
mod tests;
