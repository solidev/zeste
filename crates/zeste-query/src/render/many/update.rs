//! `UPDATE <table> SET c = u.c, … FROM unnest(…) AS u WHERE <key> =
//! u.<key>`: many rows, each by its key, each column one parameter.

use super::super::{Renderer, Sql};
use crate::dialect::Dialect;
use crate::error::Error;
use crate::query::ArrayColumn;

/// The update of `columns` of the rows of `key`'s values.
pub(crate) fn render_update_many(
    table: &'static str,
    key: &ArrayColumn,
    columns: &[ArrayColumn],
    dialect: &dyn Dialect,
) -> Result<Sql, Error> {
    if columns.is_empty() {
        return Err(Error::Unsupported(format!(
            "bulk update of `{table}` sets no column"
        )));
    }
    let mut r = Renderer {
        d: dialect,
        params: Vec::new(),
        scopes: Vec::new(),
    };
    let all: Vec<ArrayColumn> = std::iter::once(key.clone())
        .chain(columns.iter().cloned())
        .collect();
    let unnest = r.unnest(&all)?;
    let names: Vec<String> = all.iter().map(|c| r.q(c.name)).collect();
    let sets: Vec<String> = columns
        .iter()
        .map(|c| format!("{} = {}", r.q(c.name), r.unnested(c)))
        .collect();
    let text = format!(
        "UPDATE {table} AS t0\nSET {sets}\nFROM {unnest} AS u({names})\nWHERE t0.{key} = u.{key}",
        table = r.q(table),
        sets = sets.join(", "),
        names = names.join(", "),
        key = r.q(key.name),
    );
    Ok(Sql {
        text,
        params: r.params,
    })
}
