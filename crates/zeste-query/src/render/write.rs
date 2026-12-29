//! The writes into SQL: `UPDATE`, `INSERT` and `DELETE` of one table.
//!
//! A write has no joins: a condition through a relation is a subquery on
//! the key, and a path the write cannot reach is refused (`lost_scope`,
//! `through_relation`).

use std::collections::{BTreeMap, BTreeSet};

use super::desugar::desugar;
use super::{Renderer, Scope, Sql, lost_scope};
use crate::dialect::Dialect;
use crate::error::Error;
use crate::expr::{Cond, Expr, PathRef};
use crate::meta::{Hop, HopKind};
use crate::query::OnConflict;

/// Renders `UPDATE <table> SET … WHERE …`.
///
/// The filter may go through relations with `any(..)` (a sub-query). A path
/// that would need a join gives [`Written::Joins`]: an `UPDATE` has no join
/// clause here, and the caller asks again with the rows' keys.
pub(crate) fn render_update(
    table: &'static str,
    sets: &[(PathRef, Expr)],
    filters: &[Cond],
    dialect: &dyn Dialect,
) -> Result<Written, Error> {
    if sets.is_empty() {
        return Err(Error::Unsupported(format!(
            "update of `{table}` sets no column"
        )));
    }
    if filters.is_empty() {
        return Err(Error::Unsupported(format!(
            "update of `{table}` has no filter; an update of every row must say so \
             with `.filter(Cond::Const(true))`"
        )));
    }
    let mut r = Renderer {
        d: dialect,
        params: Vec::new(),
        scopes: Vec::new(),
    };
    let alias = "t0".to_owned();
    let filter = desugar(Cond::And(filters.to_vec()), table)?;
    r.scopes.push(Scope {
        alias: alias.clone(),
        root: table,
        depth: 0,
        required: BTreeSet::new(),
        joins: BTreeMap::new(),
        grouped: Vec::new(),
        extras: Vec::new(),
    });
    let mut assignments = Vec::new();
    for (column, value) in sets {
        if column.root != table || !column.hops.is_empty() {
            return Err(Error::Unsupported(format!(
                "`{}` is not a column of `{table}`: an update only sets its own columns",
                column.dotted()
            )));
        }
        let value = r.expr(value)?;
        assignments.push(format!("{} = {value}", r.q(column.col)));
    }
    let where_ = r.cond(&filter, true)?;
    let scope = r.scopes.pop().ok_or_else(lost_scope)?;
    if let Some(join) = scope.joins.values().next() {
        return Ok(Written::Joins(format!(
            "update of `{table}` filtered through the relation `{}`: {}",
            join.hop.name,
            through_relation(join.hop),
        )));
    }
    let text = format!(
        "UPDATE {} AS {}\nSET {}\nWHERE {where_}",
        r.q(table),
        r.q(&alias),
        assignments.join(", "),
    );
    Ok(Written::Sql(Sql {
        text,
        params: r.params,
    }))
}

/// An update or a delete, rendered; or why it could not be as it is.
pub(crate) enum Written {
    Sql(Sql),
    /// Its filter follows a relation, which needs a join: what to say if
    /// asking again by the rows' keys does not do.
    Joins(String),
}

/// What to write instead of a filter through a relation, in an update or
/// a delete: a key in a sub-query, or `any(..)` for a relation to many.
fn through_relation(hop: &Hop) -> String {
    match hop.kind {
        HopKind::Fk { .. } => format!(
            "filter its key with a sub-query, `{}().in_sub(..)` selecting the `{}` of `{}`",
            hop.from_col, hop.to_col, hop.to_table
        ),
        HopKind::Reverse | HopKind::M2m { .. } => "write the filter with `any(..)`".to_owned(),
    }
}

/// The columns a write statement names: its own, without hops.
fn own_column(table: &'static str, column: &PathRef, verb: &str) -> Result<&'static str, Error> {
    if column.root != table || !column.hops.is_empty() {
        return Err(Error::Unsupported(format!(
            "`{}` is not a column of `{table}`: an {verb} only sets its own columns",
            column.dotted()
        )));
    }
    Ok(column.col)
}

/// What an insert answers: these columns, after whether its row was
/// created (`xmax = 0`) for an upsert.
pub(crate) struct Returned<'a> {
    pub(crate) columns: &'a [&'static str],
    pub(crate) created: bool,
}

/// Renders `INSERT INTO <table> (…) VALUES (…) [ON CONFLICT …] RETURNING
/// <columns>`.
pub(crate) fn render_insert(
    table: &'static str,
    values: &[(PathRef, Expr)],
    conflict: Option<&OnConflict>,
    returned: Returned<'_>,
    dialect: &dyn Dialect,
) -> Result<Sql, Error> {
    let mut r = Renderer {
        d: dialect,
        params: Vec::new(),
        scopes: Vec::new(),
    };
    let mut columns = Vec::new();
    let mut rendered = Vec::new();
    for (column, value) in values {
        columns.push(r.q(own_column(table, column, "insert")?));
        // No scope is open: a value that reads a column is refused.
        if !matches!(value, Expr::Lit(_)) {
            return Err(Error::Unsupported(format!(
                "insert into `{table}`: the value of `{}` must be a literal",
                column.col
            )));
        }
        rendered.push(r.expr(value)?);
    }
    let target = if columns.is_empty() {
        // Every column takes its default.
        "DEFAULT VALUES".to_owned()
    } else {
        format!("({})\nVALUES ({})", columns.join(", "), rendered.join(", "))
    };
    let conflict = match conflict {
        Some(conflict) => format!("\n{}", r.on_conflict(table, conflict)?),
        None => String::new(),
    };
    let text = format!(
        "INSERT INTO {} {target}{conflict}\nRETURNING {}",
        r.q(table),
        r.returning(returned)
    );
    Ok(Sql {
        text,
        params: r.params,
    })
}

impl Renderer<'_> {
    /// The columns an insert answers, `(xmax = 0)` first for an upsert.
    pub(super) fn returning(&self, returned: Returned<'_>) -> String {
        let created = returned.created.then(|| "(xmax = 0)".to_owned());
        let columns = returned.columns.iter().map(|c| self.q(c));
        created
            .into_iter()
            .chain(columns)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Renders `DELETE FROM <table> WHERE …`, with the same rules for the filter
/// as an update.
pub(crate) fn render_delete(
    table: &'static str,
    filters: &[Cond],
    dialect: &dyn Dialect,
) -> Result<Written, Error> {
    if filters.is_empty() {
        return Err(Error::Unsupported(format!(
            "delete from `{table}` has no filter; deleting every row must say so with \
             `.filter(Cond::Const(true))`"
        )));
    }
    let mut r = Renderer {
        d: dialect,
        params: Vec::new(),
        scopes: Vec::new(),
    };
    let alias = "t0".to_owned();
    let filter = desugar(Cond::And(filters.to_vec()), table)?;
    r.scopes.push(Scope {
        alias: alias.clone(),
        root: table,
        depth: 0,
        required: BTreeSet::new(),
        joins: BTreeMap::new(),
        grouped: Vec::new(),
        extras: Vec::new(),
    });
    let where_ = r.cond(&filter, true)?;
    let scope = r.scopes.pop().ok_or_else(lost_scope)?;
    if let Some(join) = scope.joins.values().next() {
        return Ok(Written::Joins(format!(
            "delete from `{table}` filtered through the relation `{}`: {}",
            join.hop.name,
            through_relation(join.hop),
        )));
    }
    let text = format!(
        "DELETE FROM {} AS {}\nWHERE {where_}",
        r.q(table),
        r.q(&alias)
    );
    Ok(Written::Sql(Sql {
        text,
        params: r.params,
    }))
}
