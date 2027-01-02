//! The rows of a table written several at once: a statement for each run of
//! rows that give the same columns, their values read from JSON by
//! PostgreSQL (`json_populate_recordset`).

use std::collections::BTreeSet;

use serde_json::Value;
use zeste_query::{Table, Value as SqlValue};

use super::load::Row;
use super::order::Placed;
use super::q;
use crate::{Db, Error};

/// How many rows a statement writes at most, and how many bytes of JSON it
/// is sent before no other row joins it.
const ROWS: usize = 1_000;
const BYTES: usize = 4 << 20;

/// Rows a statement writes together: they give the same columns, and no
/// key twice (PostgreSQL refuses to update a row twice).
pub(super) struct Batch<'r> {
    /// The columns the statement writes.
    columns: Vec<&'r str>,
    /// Do the rows give their key?
    keyed: bool,
    keys: BTreeSet<String>,
    rows: usize,
    /// The rows, a JSON list left open.
    json: String,
}

impl<'r> Batch<'r> {
    fn new(columns: Vec<&'r str>, row: &Row<'_>) -> Batch<'r> {
        Batch {
            columns,
            keyed: !row.pk.is_null(),
            keys: BTreeSet::new(),
            rows: 0,
            json: "[".to_owned(),
        }
    }

    fn takes(&self, columns: &[&str], row: &Row<'_>) -> bool {
        self.rows < ROWS
            && self.json.len() < BYTES
            && self.columns == columns
            && self.keyed != row.pk.is_null()
            && !(self.keyed && self.keys.contains(&key(row)))
    }

    fn push(&mut self, row: &Row<'_>) {
        if self.rows > 0 {
            self.json.push(',');
        }
        self.json += &serde_json::json!(row.columns).to_string();
        self.keys.insert(key(row));
        self.rows += 1;
    }

    /// The parameter: the whole list.
    fn param(&self) -> SqlValue {
        SqlValue::Text(format!("{}]", self.json))
    }
}

/// A row's key as compared with another's: `7` and `"7"` are one key, a
/// UUID is one in any case.
fn key(row: &Row<'_>) -> String {
    key_text(&row.pk)
}

/// A key's value, as text.
pub(super) fn key_text(key: &Value) -> String {
    match key {
        Value::String(text) => text.to_lowercase(),
        other => other.to_string(),
    }
}

/// `rows`, in order, gathered: `columns` says those a row has written,
/// `None` when it has none to write.
pub(super) fn batches<'r>(
    rows: &[Placed<'r>],
    columns: impl Fn(&Placed<'r>) -> Option<Vec<&'r str>>,
) -> Vec<Batch<'r>> {
    let mut out: Vec<Batch<'r>> = Vec::new();
    for placed in rows {
        let Some(columns) = columns(placed) else {
            continue;
        };
        let row = placed.row;
        if !out.last().is_some_and(|batch| batch.takes(&columns, row)) {
            out.push(Batch::new(columns, row));
        }
        if let Some(batch) = out.last_mut() {
            batch.push(row);
        }
    }
    out
}

/// The columns a row is inserted with: those it gives but the late ones.
pub(super) fn written<'r>(placed: &Placed<'r>) -> Option<Vec<&'r str>> {
    let given = placed.row.columns.keys().map(String::as_str);
    Some(given.filter(|c| !placed.late.contains(c)).collect())
}

/// The late columns of a row, set once every row is in.
pub(super) fn set_after<'r>(placed: &Placed<'r>) -> Option<Vec<&'r str>> {
    let given = placed.row.columns.keys().map(String::as_str);
    let given: Vec<&str> = given.filter(|c| placed.late.contains(c)).collect();
    (!given.is_empty()).then_some(given)
}

/// The rows inserted, or updated when their key is there.
pub(super) async fn upsert(db: &Db, table: &Table, batch: &Batch<'_>) -> Result<(), Error> {
    let list: Vec<String> = batch.columns.iter().map(|c| q(c)).collect();
    let pk = q(table.primary_key);
    let updates: Vec<String> = list
        .iter()
        .filter(|c| **c != pk)
        .map(|c| format!("{c} = EXCLUDED.{c}"))
        .collect();
    let conflict = match (batch.keyed, updates.is_empty()) {
        (false, _) => String::new(),
        (true, true) => format!(" ON CONFLICT ({pk}) DO NOTHING"),
        (true, false) => format!(" ON CONFLICT ({pk}) DO UPDATE SET {}", updates.join(", ")),
    };
    let sql = format!(
        "INSERT INTO {t} ({cols}) SELECT {cols} FROM {sent}{conflict}",
        t = q(table.name),
        cols = list.join(", "),
        sent = sent(table)
    );
    db.execute_sql(&sql, &[batch.param()]).await?;
    Ok(())
}

/// The late columns of rows already in.
pub(super) async fn set_late(db: &Db, table: &Table, batch: &Batch<'_>) -> Result<(), Error> {
    let sets: Vec<String> = batch
        .columns
        .iter()
        .map(|c| format!("{} = r.{}", q(c), q(c)))
        .collect();
    let sql = format!(
        "UPDATE {t} SET {sets} FROM {sent} AS r WHERE {t}.{pk} = r.{pk}",
        t = q(table.name),
        sets = sets.join(", "),
        sent = sent(table),
        pk = q(table.primary_key)
    );
    db.execute_sql(&sql, &[batch.param()]).await?;
    Ok(())
}

/// The rows sent, read as the table's own.
fn sent(table: &Table) -> String {
    format!(
        "json_populate_recordset(CAST(NULL AS {}), CAST(CAST($1 AS text) AS json))",
        q(table.name)
    )
}
