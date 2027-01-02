//! [`load`]: fixtures written into their tables, in one transaction: the
//! tables in the order their keys need (a key to a row of the same table,
//! or of a table loaded after, set once every row is in), each row inserted or, its key already
//! there, updated; the many-to-many lists replacing the links; the
//! identities set past the keys loaded.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};
use zeste_query::{HopKind, Table, Value as SqlValue};

use super::{identity_past, q, table_of};
use crate::{Db, Error};

/// What a load wrote: the rows of each table, in the order loaded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loaded {
    /// `(table, rows)`.
    pub tables: Vec<(&'static str, usize)>,
}

/// One object of a fixture, read: its table, its key, its columns, its
/// many-to-many lists.
struct Row<'t> {
    table: &'t Table,
    pk: Value,
    columns: Map<String, Value>,
    links: Vec<(&'static str, &'static str, &'static str, Vec<Value>)>,
}

/// Writes `objects` (Django's fixture format, see the module) into
/// `tables`, in one transaction: all of them, or none.
pub async fn load(db: &Db, tables: &[Table], objects: &[Value]) -> Result<Loaded, Error> {
    let mut rows: Vec<Row<'_>> = Vec::new();
    for object in objects {
        rows.push(read(tables, object)?);
    }
    let order = ordered(tables, &rows);
    let tx = db.begin().await?;
    let mut loaded = Loaded::default();
    // A key to a row of a table loaded at or after its own (its own
    // table's, a cycle between tables): written once every row is in.
    let late: Vec<Vec<&'static str>> = (0..order.len())
        .map(|at| late_keys(order[at], &order[at..]))
        .collect();
    for (table, late) in order.iter().zip(&late) {
        let mine: Vec<&Row<'_>> = rows.iter().filter(|r| r.table.name == table.name).collect();
        for row in &mine {
            upsert(tx.db(), row, late).await?;
        }
        loaded.tables.push((table.name, mine.len()));
    }
    for (table, late) in order.iter().zip(&late) {
        let mine = rows.iter().filter(|r| r.table.name == table.name);
        for row in mine.filter(|_| !late.is_empty()) {
            set_late(tx.db(), row, late).await?;
        }
        identity_past(tx.db(), table.name, table.primary_key, table.columns).await?;
    }
    relink(tx.db(), &rows).await?;
    tx.commit().await?;
    Ok(loaded)
}

/// An object read against the tables: `fields`' names as columns (`region`
/// is `region_id` when the table has that column), a list under a
/// many-to-many relation's name its links.
fn read<'t>(tables: &'t [Table], object: &Value) -> Result<Row<'t>, Error> {
    let wrong = |why: &str| Error::Config(format!("fixtures: {why}: {object}"));
    let model = object["model"]
        .as_str()
        .ok_or_else(|| wrong("no `model`"))?;
    let table = table_of(tables, model)?;
    let fields = match &object["fields"] {
        Value::Object(fields) => fields.clone(),
        Value::Null => Map::new(),
        _ => return Err(wrong("`fields` is not an object")),
    };
    let mut row = Row {
        table,
        pk: object["pk"].clone(),
        columns: Map::new(),
        links: Vec::new(),
    };
    for (name, value) in fields {
        if let Some(link) = link_of(table, &name) {
            let keys = value.as_array().cloned().unwrap_or_default();
            row.links.push((link.0, link.1, link.2, keys));
            continue;
        }
        let has = |c: &str| table.columns.iter().any(|col| col.name == c);
        let column = match (has(&name), has(&format!("{name}_id"))) {
            (true, _) => name,
            (false, true) => format!("{name}_id"),
            _ => {
                return Err(Error::Config(format!(
                    "fixtures: {} has no column `{name}` (nor `{name}_id`)",
                    table.name
                )));
            }
        };
        row.columns.insert(column, value);
    }
    if !row.pk.is_null() {
        row.columns
            .insert(table.primary_key.to_owned(), row.pk.clone());
    }
    Ok(row)
}

/// The link table, its column to this table and its column to the
/// other, of the many-to-many relation `name` of `table`.
fn link_of(table: &Table, name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    table.relations.iter().find_map(|r| match r.hop.kind {
        HopKind::M2m {
            through,
            through_from,
            through_to,
        } if r.hop.name == name => Some((through, through_from, through_to)),
        _ => None,
    })
}

/// The tables of `rows`, each after those its keys point to (among them).
fn ordered<'t>(tables: &'t [Table], rows: &[Row<'t>]) -> Vec<&'t Table> {
    let mut wanted: Vec<&Table> = tables
        .iter()
        .filter(|t| rows.iter().any(|r| r.table.name == t.name))
        .collect();
    let mut out: Vec<&Table> = Vec::new();
    while !wanted.is_empty() {
        let ready = wanted.iter().position(|t| {
            t.columns.iter().all(|c| match &c.references {
                Some(r) => r.table == t.name || !wanted.iter().any(|w| w.name == r.table),
                None => true,
            })
        });
        // A cycle between tables: the first left, its keys as they come.
        out.push(wanted.remove(ready.unwrap_or(0)));
    }
    out
}

/// The nullable keys of `table` to a table of `from_here` (itself and
/// those loaded after it: a tree's parent, a cycle between tables):
/// written once every row is in.
fn late_keys(table: &Table, from_here: &[&Table]) -> Vec<&'static str> {
    table
        .columns
        .iter()
        .filter(|c| c.nullable)
        .filter(|c| {
            c.references
                .is_some_and(|r| from_here.iter().any(|t| t.name == r.table))
        })
        .map(|c| c.name)
        .collect()
}

/// The row inserted, or updated when its key is there: its columns read
/// from its JSON by PostgreSQL (`json_populate_record`), the `late` ones
/// left for later.
async fn upsert(db: &Db, row: &Row<'_>, late: &[&str]) -> Result<(), Error> {
    let table = row.table;
    let columns: Vec<&String> = row
        .columns
        .keys()
        .filter(|c| !late.contains(&c.as_str()))
        .collect();
    let list: Vec<String> = columns.iter().map(|c| q(c)).collect();
    let updates: Vec<String> = list
        .iter()
        .filter(|c| **c != q(table.primary_key))
        .map(|c| format!("{c} = EXCLUDED.{c}"))
        .collect();
    let conflict = match (row.pk.is_null(), updates.is_empty()) {
        (true, _) => String::new(),
        (false, true) => format!(" ON CONFLICT ({}) DO NOTHING", q(table.primary_key)),
        (false, false) => format!(
            " ON CONFLICT ({}) DO UPDATE SET {}",
            q(table.primary_key),
            updates.join(", ")
        ),
    };
    let sql = format!(
        "INSERT INTO {t} ({cols}) SELECT {cols} FROM json_populate_record(CAST(NULL AS {t}), \
         CAST(CAST($1 AS text) AS json)){conflict}",
        t = q(table.name),
        cols = list.join(", ")
    );
    let json = Value::Object(row.columns.clone()).to_string();
    db.execute_sql(&sql, &[SqlValue::Text(json)]).await?;
    Ok(())
}

/// The `late` columns of a row whose key is given.
async fn set_late(db: &Db, row: &Row<'_>, late: &[&str]) -> Result<(), Error> {
    let given: Vec<&&str> = late
        .iter()
        .filter(|c| row.columns.contains_key(**c))
        .collect();
    if given.is_empty() || row.pk.is_null() {
        return Ok(());
    }
    let table = row.table;
    let sets: Vec<String> = given
        .iter()
        .map(|c| format!("{} = r.{}", q(c), q(c)))
        .collect();
    let sql = format!(
        "UPDATE {t} SET {sets} FROM json_populate_record(CAST(NULL AS {t}), CAST(CAST($1 AS text) AS json)) \
         AS r WHERE {t}.{pk} = r.{pk}",
        t = q(table.name),
        sets = sets.join(", "),
        pk = q(table.primary_key)
    );
    let json = Value::Object(row.columns.clone()).to_string();
    db.execute_sql(&sql, &[SqlValue::Text(json)]).await?;
    Ok(())
}

/// A many-to-many relation as its link table holds it: the table, its
/// column to the rows, its column to the others.
type Link = (&'static str, &'static str, &'static str);

/// How many rows, or links, a statement on a link table is about.
const LINKS: usize = 10_000;

/// The links the rows give, relation by relation: each replaces those its
/// rows had.
async fn relink(db: &Db, rows: &[Row<'_>]) -> Result<(), Error> {
    // A row given twice has the links it gave last.
    let mut last: BTreeMap<(Link, String), usize> = BTreeMap::new();
    let mut relations: BTreeMap<Link, Vec<(&Value, &[Value])>> = BTreeMap::new();
    for row in rows {
        for (through, from, to, keys) in &row.links {
            let link = (*through, *from, *to);
            let given = relations.entry(link).or_default();
            let at = *last
                .entry((link, row.pk.to_string()))
                .or_insert(given.len());
            match given.get_mut(at) {
                Some(before) => before.1 = keys,
                None => given.push((&row.pk, keys)),
            }
        }
    }
    for (link, given) in &relations {
        relink_one(db, *link, given).await?;
    }
    Ok(())
}

/// The links of one relation replaced, for these rows: the keys are read
/// from JSON as the link table's own columns, so that its indexes serve.
async fn relink_one(
    db: &Db,
    (through, from, to): Link,
    given: &[(&Value, &[Value])],
) -> Result<(), Error> {
    let (t, f, o) = (q(through), q(from), q(to));
    let sent =
        format!("json_populate_recordset(CAST(NULL AS {t}), CAST(CAST($1 AS text) AS json))");
    let delete = format!("DELETE FROM {t} WHERE {f} IN (SELECT {f} FROM {sent})");
    for rows in given.chunks(LINKS) {
        let owners = rows.iter().map(|(pk, _)| serde_json::json!({ from: pk }));
        let json = Value::Array(owners.collect()).to_string();
        db.execute_sql(&delete, &[SqlValue::Text(json)]).await?;
    }
    let mut links: Vec<Value> = Vec::new();
    for (pk, keys) in given {
        // In the order given (a gallery's); a key given twice is one link.
        let mut seen = BTreeSet::new();
        for key in keys.iter().filter(|key| seen.insert(key.to_string())) {
            links.push(serde_json::json!({ from: pk, to: key }));
        }
    }
    let insert = format!("INSERT INTO {t} ({f}, {o}) SELECT {f}, {o} FROM {sent}");
    for links in links.chunks(LINKS) {
        let json = Value::Array(links.to_vec()).to_string();
        db.execute_sql(&insert, &[SqlValue::Text(json)]).await?;
    }
    Ok(())
}
