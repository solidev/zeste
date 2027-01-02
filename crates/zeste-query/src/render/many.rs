//! Statements of many rows: `INSERT … SELECT … FROM unnest(…) WITH
//! ORDINALITY … ORDER BY` (here), `UPDATE … FROM unnest(…)`
//! (`update.rs`), each column one array parameter (`arrays.rs`), an
//! array column's rows as their texts (`literal.rs`).

mod arrays;
mod literal;
mod update;

pub(crate) use update::render_update_many;

use super::{Renderer, Sql};
use crate::dialect::Dialect;
use crate::error::Error;
use crate::query::{ArrayColumn, OnConflict};

/// The name of the rows' rank in `unnest(…) WITH ORDINALITY`: one no
/// column of a model has.
const RANK: &str = "zeste_rank";

/// `INSERT INTO <table> (…) SELECT … FROM unnest(…) WITH ORDINALITY AS u
/// ORDER BY u.rank [ON CONFLICT …] RETURNING …`: the rows in the order
/// given, which `RETURNING` follows.
pub(crate) fn render_insert_many(
    table: &'static str,
    columns: &[ArrayColumn],
    conflict: Option<&OnConflict>,
    returning: &[&'static str],
    dialect: &dyn Dialect,
) -> Result<Sql, Error> {
    let mut r = Renderer {
        d: dialect,
        params: Vec::new(),
        scopes: Vec::new(),
    };
    let unnest = r.unnest(columns)?;
    let names: Vec<String> = columns.iter().map(|c| r.q(c.name)).collect();
    let selected: Vec<String> = columns.iter().map(|c| r.unnested(c)).collect();
    let conflict = match conflict {
        Some(conflict) => format!("\n{}", r.on_conflict(table, conflict)?),
        None => String::new(),
    };
    let returning = match returning {
        [] => String::new(),
        columns => {
            let created = false;
            let returned = super::Returned { columns, created };
            format!("\nRETURNING {}", r.returning(returned))
        }
    };
    let text = format!(
        "INSERT INTO {table} ({names})\nSELECT {selected}\nFROM {unnest} WITH ORDINALITY AS u({names}, {rank})\n\
         ORDER BY u.{rank}{conflict}{returning}",
        table = r.q(table),
        names = names.join(", "),
        selected = selected.join(", "),
        rank = r.q(RANK),
    );
    Ok(Sql {
        text,
        params: r.params,
    })
}

#[cfg(test)]
mod tests;
