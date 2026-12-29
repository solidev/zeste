//! What `zeste check` says of a resource's pagination ([`problems`]): a
//! `max_rows` missing or unread (`unpaged.rs`); an ordering a cursor
//! cannot follow (a column that may be null, a type it
//! cannot hold), when the derive could not see it; and a cursor whose
//! default ordering no index serves.

use zeste_query::{Expr, Model, OrderItem, PathRef, Table};

use super::{Pagination, Paging};
use crate::auth::Ctx;
use crate::ordering::probe::Held;
use crate::ordering::{OrderField, Ordering};

/// What `zeste check` says of a resource's pagination: its problems (an
/// ordering name a cursor cannot follow, when the derive could not see it:
/// an `OrderItem` written by hand, or the application's default mode) and
/// its warnings (a cursor whose default ordering no index serves).
pub fn problems<R: crate::Resource>(
    defaults: Paging,
    tables: &[zeste_query::Table],
) -> (Vec<String>, Vec<String>) {
    if let Some(problem) = super::unpaged::problem::<R>(defaults) {
        return (vec![problem], Vec::new());
    }
    if R::PAGE.pagination(defaults) != Pagination::Cursor {
        return (Vec::new(), Vec::new());
    }
    // A context outside any request: its database is never asked.
    let Ok(db) = zeste_db::Db::connect("postgres://zeste-check@127.0.0.1:1/none") else {
        return (Vec::new(), Vec::new());
    };
    let ctx = Ctx::new(db, None);
    let ordering = R::ordering();
    let held = R::cursor_held(&ctx);
    let problems = ordering
        .fields
        .iter()
        .filter_map(|field| field_problem(R::PATH, &ctx, field, &held, tables))
        .collect();
    let warnings = index_warning::<R::Model>(R::PATH, &ctx, &ordering, tables)
        .into_iter()
        .collect();
    (problems, warnings)
}

/// Why a cursor cannot follow the ordering name `field`: it orders by a
/// value computed, through a relation to many, or by a column of a type
/// a cursor cannot hold. `None` when it can.
fn field_problem(
    path: &str,
    ctx: &Ctx,
    field: &OrderField,
    held: &[(&'static str, Held)],
    tables: &[Table],
) -> Option<String> {
    let item = (field.item)(ctx)?;
    if let Some(what) = crate::ordering::cursor_problem(&item) {
        return Some(format!(
            "/{path}: the ordering name `{}` orders by {what}, and the list is paginated by a \
             cursor, which follows columns: order it by columns, or paginate it by pages or \
             by limit and offset",
            field.name
        ));
    }
    let Expr::Col(column) = &item.expr else {
        return None;
    };
    // The column's type: as the derive probed it, or, for an
    // `OrderItem` written by hand, its SQL type in the schema.
    let probed = held
        .iter()
        .find(|(name, _)| *name == field.name)
        .map(|(_, held)| *held);
    match unheld(column, probed, tables)? {
        None => Some(format!(
            "/{path}: the ordering name `{}` orders through a relation to many, and the list \
             is paginated by a cursor, which follows columns of one row each: order it by \
             columns, or paginate it by pages or by limit and offset",
            field.name
        )),
        Some(ty) => Some(format!(
            "/{path}: the ordering name `{}` orders by `{}`, of type `{ty}`, and the list is \
             paginated by a cursor, which cannot hold it (it holds integers, numbers, \
             numerics, booleans, texts, choices, enums, dates, timestamps, times, intervals, uuids): order it by \
             another column, or paginate it by pages or by limit and offset",
            field.name,
            column.dotted()
        )),
    }
}

/// What a cursor cannot hold of `column`: `Some(None)` a column reached
/// through a relation to many, `Some(Some(type))` a type it has no kind
/// for; `None` when it holds it. As the derive `probed` it, or, for an
/// `OrderItem` written by hand, by its SQL type in the schema.
fn unheld(column: &PathRef, probed: Option<Held>, tables: &[Table]) -> Option<Option<String>> {
    match probed {
        Some(Held::Yes) => None,
        Some(Held::Many) => Some(None),
        Some(Held::No(ty)) => Some(Some(crate::ordering::probe::column_type(ty))),
        Some(Held::ByHand) | None => {
            if column.hops.iter().any(|hop| hop.multi()) {
                Some(None)
            } else {
                let table = column.hops.last().map_or(column.root, |hop| hop.to_table);
                tables
                    .iter()
                    .find(|t| t.name == table)
                    .and_then(|t| t.columns.iter().find(|c| c.name == column.col))
                    .filter(|c| !sql_type_held(c.sql_type))
                    .map(|c| Some(c.sql_type.to_owned()))
            }
        }
    }
}

/// The default ordering a cursor follows, by the model's own columns up
/// to its key: what an index of its table serves.
struct Followed {
    /// Its name, as a request gives it (`-date,name`).
    name: String,
    columns: Vec<&'static str>,
    /// Each column's direction: descending or not.
    directions: Vec<bool>,
}

/// The warning when no index serves the default ordering a cursor
/// follows: each page then reads and sorts every row the filters keep.
fn index_warning<M: Model>(
    path: &str,
    ctx: &Ctx,
    ordering: &Ordering,
    tables: &[Table],
) -> Option<String> {
    let (model, key) = (M::TABLE, M::PK);
    let (name, order) = ordering.resolve_named(ctx);
    let followed = match Followed::of(path, model, key, name, &order) {
        Ok(followed) => followed,
        Err(warning) => return warning,
    };
    let table = tables.iter().find(|table| table.name == model)?;
    followed.unserved(path, key, table)
}

impl Followed {
    /// The columns of `order` up to the key, each of `model`: `Err` with
    /// the warning to give when a term is a column of another table, or
    /// none for a term that is no column (the cursor refuses it on its
    /// own).
    fn of(
        path: &str,
        model: &'static str,
        key: &'static str,
        name: String,
        order: &[OrderItem],
    ) -> Result<Followed, Option<String>> {
        let mut columns = Vec::new();
        let mut directions = Vec::new();
        for item in order {
            match &item.expr {
                Expr::Col(column) if column.hops.is_empty() && column.root == model => {
                    columns.push(column.col);
                    directions.push(item.desc);
                    if column.col == key {
                        break;
                    }
                }
                Expr::Col(column) => {
                    return Err(Some(format!(
                        "/{path}: a cursor follows `{name}`, which orders by `{}`, a column of \
                         another table: no index of `{model}` serves it, each page reads and sorts \
                         every row the filters keep",
                        column.dotted(),
                    )));
                }
                _ => return Err(None),
            }
        }
        Ok(Followed {
            name,
            columns,
            directions,
        })
    }

    /// The warning when no index of `table` starts with the columns before
    /// the key (an index on the key alone is the primary key's), or when
    /// they go both ways and no index written as SQL may say so.
    fn unserved(&self, path: &str, key: &'static str, table: &Table) -> Option<String> {
        let (name, model) = (&self.name, table.name);
        let ordered: Vec<&str> = self
            .columns
            .iter()
            .copied()
            .take_while(|column| *column != key)
            .collect();
        if ordered.is_empty() {
            // By its key: the primary key's index.
            return None;
        }
        let starts =
            |index: &[&str]| index.len() >= ordered.len() && index[..ordered.len()] == ordered[..];
        let indexed = (table.indexes.iter())
            .any(|index| index.sql.is_none() && starts(index.columns))
            || table.uniques.iter().any(|unique| starts(unique.columns))
            || (ordered.len() == 1 && ordered[0] == table.primary_key);
        let directions = &self.directions;
        let mixed = directions.iter().any(|d| *d != directions[0]);
        let by_hand = table.indexes.iter().any(|index| index.sql.is_some());
        let mut with_key = ordered.clone();
        with_key.push(key);
        if !indexed && !by_hand {
            Some(format!(
                "/{path}: a cursor follows `{}`, and no index of `{model}` starts with ({}): each \
                 page reads and sorts every row the filters keep. Add `#[index(on({}))]` to its model",
                if name.is_empty() { key } else { name.as_str() },
                ordered.join(", "),
                with_key.join(", ")
            ))
        } else if mixed && !by_hand {
            Some(format!(
                "/{path}: a cursor follows `{name}`, whose terms go both ways ({}): an index on \
                 ({}) is read one way only; write one in those directions as SQL \
                 (`#[index(name = \"…\", sql = \"…\")]`)",
                self.columns
                    .iter()
                    .zip(directions)
                    .map(|(c, d)| format!("{c} {}", if *d { "DESC" } else { "ASC" }))
                    .collect::<Vec<_>>()
                    .join(", "),
                with_key.join(", ")
            ))
        } else {
            None
        }
    }
}

/// Does a cursor hold a value of this SQL type (`zeste check`, for an
/// ordering name written as an `OrderItem` by hand)? The types it has a
/// kind for; an array, JSON, a geometry, a vector, bytes, an address, a
/// time with a zone not. A name it does not know is taken for
/// an enum's (`CREATE TYPE … AS ENUM`), which it holds: the derive knows
/// better, from the Rust type, for the names it writes.
pub(super) fn sql_type_held(sql: &str) -> bool {
    let sql = sql.trim().to_ascii_lowercase();
    if sql.ends_with(']') {
        return false;
    }
    let base = sql.split('(').next().unwrap_or("").trim();
    match base {
        "smallint"
        | "integer"
        | "int"
        | "bigint"
        | "int2"
        | "int4"
        | "int8"
        | "real"
        | "double precision"
        | "float4"
        | "float8"
        | "numeric"
        | "decimal"
        | "boolean"
        | "bool"
        | "text"
        | "character varying"
        | "varchar"
        | "character"
        | "char"
        | "bpchar"
        | "citext"
        | "date"
        | "timestamp"
        | "timestamptz"
        | "timestamp without time zone"
        | "timestamp with time zone"
        | "time"
        | "time without time zone"
        | "interval"
        | "uuid" => true,
        "json"
        | "jsonb"
        | "geometry"
        | "geography"
        | "vector"
        | "tsvector"
        | "tsquery"
        | "bytea"
        | "inet"
        | "cidr"
        | "macaddr"
        | "timetz"
        | "time with time zone"
        | "point"
        | "line"
        | "box"
        | "polygon"
        | "circle"
        | "path"
        | "lseg"
        | "xml"
        | "money"
        | "hstore"
        | "int4range"
        | "int8range"
        | "numrange"
        | "daterange"
        | "tsrange"
        | "tstzrange" => false,
        _ => true,
    }
}
