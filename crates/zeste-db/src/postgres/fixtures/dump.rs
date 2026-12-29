//! [`dump`]: the rows of tables as fixtures, each table's in the order of
//! its key, its many-to-many relations as lists of keys.

use serde_json::{Map, Value};
use zeste_query::{HopKind, Table};

use super::q;
use crate::{Db, Error};

/// Every row of `tables`, as fixtures: `{"model": table, "pk": key,
/// "fields": {column: value, relation: [keys]}}`. Each value is
/// PostgreSQL's JSON of it (`row_to_json`): a geography's text, a vector's
/// list, which a load reads back.
pub async fn dump(db: &Db, tables: &[Table]) -> Result<Vec<Value>, Error> {
    let mut out = Vec::new();
    for table in tables {
        let links = links_of(db, table).await?;
        let sql = format!(
            "SELECT CAST(row_to_json(t) AS text) FROM {} AS t ORDER BY t.{}",
            q(table.name),
            q(table.primary_key)
        );
        let rows: Vec<(String,)> = db.query_sql(&sql, &[]).await?;
        for (row,) in rows {
            let Value::Object(mut fields) = serde_json::from_str(&row).map_err(read_back)? else {
                continue;
            };
            let pk = fields.remove(table.primary_key).unwrap_or(Value::Null);
            for (relation, keys) in &links {
                let mine = keys.get(&pk.to_string()).cloned();
                fields.insert(
                    (*relation).to_owned(),
                    mine.unwrap_or(Value::Array(Vec::new())),
                );
            }
            out.push(serde_json::json!({ "model": table.name, "pk": pk, "fields": fields }));
        }
    }
    Ok(out)
}

/// The many-to-many relations `table` declares, each the related keys of
/// each of its rows (by the row's key, as JSON text).
async fn links_of(
    db: &Db,
    table: &Table,
) -> Result<Vec<(&'static str, Map<String, Value>)>, Error> {
    let mut out = Vec::new();
    for relation in table.relations {
        let HopKind::M2m {
            through,
            through_from,
            through_to,
        } = relation.hop.kind
        else {
            continue;
        };
        let sql = format!(
            "SELECT CAST(json_object_agg(f, k) AS text) FROM (SELECT CAST({} AS text) AS f, \
             json_agg({} ORDER BY {}) AS k FROM {} GROUP BY {}) AS l",
            q(through_from),
            q(through_to),
            q(through_to),
            q(through),
            q(through_from)
        );
        let rows: Vec<(Option<String>,)> = db.query_sql(&sql, &[]).await?;
        let keys = match rows.into_iter().next().and_then(|(text,)| text) {
            Some(text) => match serde_json::from_str(&text).map_err(read_back)? {
                Value::Object(keys) => keys,
                _ => Map::new(),
            },
            None => Map::new(),
        };
        // Keyed by the row's key as JSON writes it: `1`, `"a-uuid"`.
        let keys = keys.into_iter().map(|(k, v)| (json_key(&k), v)).collect();
        out.push((relation.hop.name, keys));
    }
    Ok(out)
}

/// A key's text as `Value::to_string` writes it: a number as it is, any
/// other text quoted.
fn json_key(text: &str) -> String {
    match text.parse::<i64>() {
        Ok(n) => n.to_string(),
        Err(_) => Value::String(text.to_owned()).to_string(),
    }
}

/// PostgreSQL's JSON that does not read back: never, but said.
fn read_back(error: serde_json::Error) -> Error {
    Error::Config(format!("fixtures: a row's JSON: {error}"))
}
