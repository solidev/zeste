//! Deleting an object with what depends on it, and saying what went.
//!
//! [`cascade`] walks what the tables say happens to the rows that point to
//! a deleted one (`#[fk(.., on_delete = …)]`), as Django's collector does:
//!
//! - `cascade`: the rows are deleted too, and what points to them in turn;
//! - `set_null`: the column is emptied;
//! - `restrict` and `no_action`: the deletion is refused
//!   ([`Error::Referenced`], a 409 through the API) while such a row
//!   exists that is not deleted with the rest;
//! - the rows of the link tables (m2m) of a deleted row are deleted.
//!
//! It does so whoever applies the rule otherwise: the database
//! (`ON DELETE CASCADE`, a native application's keys) or nobody (`in_code`,
//! a database Django made, whose keys do nothing). On the first, the
//! database finds nothing left to do; on both, the walk is what counts the
//! rows, which a database's cascade does not tell. [`safe_delete`] answers
//! that count.
//!
//! The tables of `schema` are known: the models', and the foreign tables
//! of the application (`Table::foreign`, tables no model describes). A
//! table outside them that points to a deleted row makes the database
//! refuse the deletion: constraints are checked at once, deferred or not,
//! so that a deletion that is only tried (and rolled back) is refused too.

use std::collections::BTreeMap;

use zeste_db::{Db, Error};
use zeste_query::{OnDelete, Table, Value};

/// What a deletion removed, or would remove when it is only tried: the
/// number of rows, and how many per table (link tables included), tables
/// without a deleted row left out. What [`safe_delete`] answers:
/// `{"count": 4, "details": [["timetable_stop", 3], ["timetable_journey", 1]]}`.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct Consequences {
    /// How many rows the deletion removes, the object's included.
    pub count: i64,
    /// How many per table: `[table, rows]`, the tables without a deleted
    /// row left out.
    pub details: Vec<(&'static str, i64)>,
}

// What `#[derive(JsonSchema)]` would write (zeste-api cannot use its own
// derive, which names `::zeste`).
impl crate::openapi::JsonSchema for Consequences {
    fn schema(components: &mut crate::openapi::Components) -> serde_json::Value {
        components.named_type::<Self>("Consequences", |_| {
            serde_json::json!({
                "type": "object",
                "description": "What a deletion removed, or would remove when it is only tried.",
                "properties": {
                    "count": {
                        "type": "integer",
                        "description": "How many rows the deletion removes, the object's included."
                    },
                    "details": {
                        "type": "array",
                        "description": "How many per table: `[table, rows]`, the tables without a deleted row left out.",
                        "items": {
                            "type": "array",
                            "prefixItems": [{ "type": "string" }, { "type": "integer" }],
                            "minItems": 2,
                            "maxItems": 2
                        }
                    }
                },
                "required": ["count", "details"]
            })
        })
    }
}

// The keys are carried as text, whatever their type (an integer, a
// uuid): each statement converts its parameter to the column's own type,
// so that the column's index is used.
struct Collected {
    key: &'static str,
    ids: Vec<String>,
    /// How far from the first table: the farthest rows are deleted first.
    depth: usize,
}

async fn keys(db: &Db, sql: &str, ids: &[String]) -> Result<Vec<String>, Error> {
    let rows: Vec<(String,)> = db.query_sql(sql, &[Value::TextArray(ids.to_vec())]).await?;
    Ok(rows.into_iter().map(|row| row.0).collect())
}

/// The SQL type of `column` of `table`, as the schema says it: a model's
/// column, or a link table's (its keys' types).
fn type_of(schema: &[Table], table: &str, column: &str) -> &'static str {
    let model = schema
        .iter()
        .find(|t| t.name == table)
        .and_then(|t| t.columns.iter().find(|c| c.name == column))
        .map(|c| c.sql_type);
    let link = || {
        schema
            .iter()
            .flat_map(|t| t.links)
            .find_map(|l| match l.name == table {
                true if l.from_column == column => Some(l.from_type),
                true if l.to_column == column => Some(l.to_type),
                _ => None,
            })
    };
    model.or_else(link).unwrap_or("bigint")
}

/// Does anything point to the row `id` of `table`: a key of a table of
/// `schema`, or a link table of one? What a shared row (an image in two
/// galleries, a logo) is kept for when one of its users lets it go.
pub async fn used(
    db: &Db,
    schema: &[Table],
    table: &'static str,
    id: impl zeste_query::Key,
) -> Result<bool, Error> {
    let id = id.value();
    let mut checks: Vec<(&'static str, &'static str)> = Vec::new();
    for other in schema {
        for column in other.columns {
            if column.references.is_some_and(|r| r.table == table) {
                checks.push((other.name, column.name));
            }
        }
        for link in other.links {
            if link.to_table == table {
                checks.push((link.name, link.to_column));
            }
            if link.from_table == table {
                checks.push((link.name, link.from_column));
            }
        }
    }
    checks.sort_unstable();
    checks.dedup();
    for (name, column) in checks {
        let sql = format!("SELECT 1 FROM \"{name}\" WHERE \"{column}\" = $1 LIMIT 1");
        let rows: Vec<(i32,)> = db.query_sql(&sql, std::slice::from_ref(&id)).await?;
        if !rows.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A key as the text the deletion's statements cast to the column's type
/// (`12`, a UUID's hyphenated form, a text key as it is).
fn key_text(key: &impl zeste_query::Key) -> String {
    match key.to_json() {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    }
}

/// Deletes the rows `ids` of `table` and everything that goes with them.
/// Run it in a transaction: rolled back, it tells what a deletion would do.
pub async fn cascade(
    db: &Db,
    schema: &[Table],
    table: &'static str,
    ids: Vec<impl zeste_query::Key>,
) -> Result<Consequences, Error> {
    let ids: Vec<String> = ids.iter().map(key_text).collect();
    let Some(key) = schema
        .iter()
        .find(|t| t.name == table)
        .map(|t| t.primary_key)
    else {
        return Err(Error::Config(format!(
            "{table} is not in the schema given to the deletion"
        )));
    };
    let mut collecting = Collecting::new(schema);
    collecting.walk(db, table, key, ids).await?;
    collecting.refused(db).await?;
    collecting.delete(db).await
}

/// A key that refuses a deletion (`restrict`, `no_action`): its table, that
/// table's key, its column, the ids it would point to, the table it points
/// to.
type Refusing = (
    &'static str,
    &'static str,
    &'static str,
    Vec<String>,
    &'static str,
);

/// What [`cascade`] finds before it deletes anything: the rows to delete
/// by table, the columns to empty, the rows of link tables, the keys that
/// may refuse.
struct Collecting<'a> {
    schema: &'a [Table],
    collected: BTreeMap<&'static str, Collected>,
    /// The columns to empty: (table, column, the ids they point to).
    nulls: Vec<(&'static str, &'static str, Vec<String>)>,
    /// The rows of link tables to delete: (table, column, the ids).
    links: Vec<(&'static str, &'static str, Vec<String>)>,
    /// The keys that refuse. Checked once everything is collected: a row
    /// that goes with the rest does not refuse anything.
    refusing: Vec<Refusing>,
}

impl<'a> Collecting<'a> {
    fn new(schema: &'a [Table]) -> Collecting<'a> {
        Collecting {
            schema,
            collected: BTreeMap::new(),
            nulls: Vec::new(),
            links: Vec::new(),
            refusing: Vec::new(),
        }
    }

    /// The SQL type of `column` of `table`.
    fn ty(&self, table: &str, column: &str) -> &'static str {
        type_of(self.schema, table, column)
    }

    /// Collects the rows `ids` of `table` (its key `key`), then what points
    /// to them, table after table, each row once, at the farthest depth it
    /// was reached.
    async fn walk(
        &mut self,
        db: &Db,
        table: &'static str,
        key: &'static str,
        ids: Vec<String>,
    ) -> Result<(), Error> {
        let mut queue = vec![(table, key, ids, 0usize)];
        while let Some((name, key, ids, depth)) = queue.pop() {
            let entry = self.collected.entry(name).or_insert(Collected {
                key,
                ids: Vec::new(),
                depth,
            });
            entry.depth = entry.depth.max(depth);
            let new: Vec<String> = ids
                .into_iter()
                .filter(|id| !entry.ids.contains(id))
                .collect();
            if new.is_empty() {
                continue;
            }
            entry.ids.extend(new.iter().cloned());
            self.follow(db, name, &new, depth, &mut queue).await?;
        }
        Ok(())
    }

    /// What happens to the rows that point to the rows `new` of `name`, as
    /// each key says: the rows of a `cascade` queued, a `set_null`'s column
    /// to empty, a `restrict`'s or `no_action`'s key to check; their rows
    /// in link tables to delete.
    async fn follow(
        &mut self,
        db: &Db,
        name: &'static str,
        new: &[String],
        depth: usize,
        queue: &mut Vec<(&'static str, &'static str, Vec<String>, usize)>,
    ) -> Result<(), Error> {
        for other in self.schema {
            for column in other.columns {
                let Some(reference) = column.references.filter(|r| r.table == name) else {
                    continue;
                };
                match reference.on_delete {
                    OnDelete::Cascade => {
                        let sql = format!(
                            "SELECT CAST(\"{}\" AS text) FROM \"{}\" WHERE \"{}\" = ANY(CAST(CAST($1 AS text[]) AS {}[]))",
                            other.primary_key, other.name, column.name, column.sql_type
                        );
                        let below = keys(db, &sql, new).await?;
                        if !below.is_empty() {
                            queue.push((other.name, other.primary_key, below, depth + 1));
                        }
                    }
                    OnDelete::SetNull => self.nulls.push((other.name, column.name, new.to_vec())),
                    OnDelete::Restrict | OnDelete::NoAction => self.refusing.push((
                        other.name,
                        other.primary_key,
                        column.name,
                        new.to_vec(),
                        name,
                    )),
                }
            }
            for link in other.links {
                if link.from_table == name {
                    self.links.push((link.name, link.from_column, new.to_vec()));
                }
                if link.to_table == name {
                    self.links.push((link.name, link.to_column, new.to_vec()));
                }
            }
        }
        Ok(())
    }

    /// Refuses the deletion ([`Error::Referenced`]) while a key that
    /// refuses points to a row collected from a row that is not.
    async fn refused(&self, db: &Db) -> Result<(), Error> {
        for (other, key, column, ids, target) in &self.refusing {
            let sql = format!(
                "SELECT CAST(\"{key}\" AS text) FROM \"{other}\" WHERE \"{column}\" = ANY(CAST(CAST($1 AS text[]) AS {}[]))",
                self.ty(other, column)
            );
            let pointing = keys(db, &sql, ids).await?;
            let going = self.collected.get(other).map_or(&[][..], |c| &c.ids[..]);
            if pointing.iter().any(|id| !going.contains(id)) {
                return Err(Error::Referenced {
                    table: (*target).to_owned(),
                    by: format!("{other}.{column}"),
                });
            }
        }
        Ok(())
    }

    /// Empties the columns, deletes the rows of the link tables, then the
    /// rows collected, the farthest first; counts what went by table.
    async fn delete(mut self, db: &Db) -> Result<Consequences, Error> {
        db.batch_execute("SET CONSTRAINTS ALL IMMEDIATE").await?;
        for (name, column, ids) in &self.nulls {
            let sql = format!(
                "UPDATE \"{name}\" SET \"{column}\" = NULL WHERE \"{column}\" = ANY(CAST(CAST($1 AS text[]) AS {}[]))",
                self.ty(name, column)
            );
            db.execute_sql(&sql, &[Value::TextArray(ids.clone())])
                .await?;
            // Raw SQL: the observers (the cache) are told what it changed.
            db.wrote(name);
        }
        let mut counts: Vec<(&'static str, i64)> = Vec::new();
        for (name, column, ids) in std::mem::take(&mut self.links) {
            // A link table's columns are its models' keys' types.
            let sql = format!(
                "DELETE FROM \"{name}\" WHERE \"{column}\" = ANY(CAST(CAST($1 AS text[]) AS {}[]))",
                self.ty(name, column)
            );
            count(
                &mut counts,
                name,
                db.execute_sql(&sql, &[Value::TextArray(ids)]).await?,
            );
            db.wrote(name);
        }
        let mut tables: Vec<(&'static str, Collected)> = self.collected.into_iter().collect();
        tables.sort_by_key(|table| std::cmp::Reverse(table.1.depth));
        for (name, rows) in tables {
            let sql = format!(
                "DELETE FROM \"{name}\" WHERE \"{}\" = ANY(CAST(CAST($1 AS text[]) AS {}[]))",
                rows.key,
                type_of(self.schema, name, rows.key)
            );
            count(
                &mut counts,
                name,
                db.execute_sql(&sql, &[Value::TextArray(rows.ids)]).await?,
            );
            db.wrote(name);
        }
        counts.retain(|(_, count)| *count > 0);
        Ok(Consequences {
            count: counts.iter().map(|(_, count)| count).sum(),
            details: counts,
        })
    }
}

/// Adds `rows` deleted from `name` to the counts by table.
fn count(counts: &mut Vec<(&'static str, i64)>, name: &'static str, rows: u64) {
    let rows = i64::try_from(rows).unwrap_or(i64::MAX);
    match counts.iter_mut().find(|(n, _)| *n == name) {
        Some((_, count)) => *count += rows,
        None => counts.push((name, rows)),
    }
}

/// `?doit=really`: what [`safe_delete`] reads, the deletion confirmed.
/// A resource that deletes through it lists it,
/// `#[resource(.., parameters(SafeDelete))]`: without it, `safe_delete`
/// does not compile for that resource.
#[derive(Debug, Default)]
pub struct SafeDelete {
    /// `really` deletes; nothing only tries; another value is a 400, as any
    /// typed parameter that does not parse.
    pub doit: Option<Doit>,
}

/// [`SafeDelete::doit`]'s only value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doit {
    /// `really`: delete.
    Really,
}

impl crate::parameters::ParamType for Doit {
    fn parse(raw: &str) -> Result<Self, crate::Message> {
        match raw {
            "really" => Ok(Doit::Really),
            _ => Err(crate::Msg::Really.into()),
        }
    }
    fn schema() -> serde_json::Value {
        crate::parameters::enum_schema(&["really"])
    }
}

impl crate::parameters::Parameters for SafeDelete {
    const NAMES: &'static [&'static str] = &["doit"];
    const ON: &'static [&'static str] = &["destroy"];
    fn read(parser: &mut crate::Parser<'_>) -> Self {
        SafeDelete {
            doit: parser.param(&["doit"]),
        }
    }
    fn describe() -> Vec<crate::openapi::Parameter> {
        vec![
            crate::openapi::Parameter::new(
                "doit",
                <Doit as crate::parameters::ParamType>::schema(),
            )
            .described(
                "`really` deletes; without it the deletion is only tried, and the \
                     answer says what it would remove.",
            ),
        ]
    }
}

/// A deletion tried unless confirmed (`?doit=really`), answered with what
/// it removed ([`Consequences`]): `{"count": 4, "details":
/// [["timetable_stop", 3], …]}`, the
/// object's row and every row that went with it ([`cascade`]), by table
/// name. Only tried, its transaction is rolled back: the answer says what
/// a confirmed one would do.
///
/// For a resource's `Writes::deleting`, which runs in the deletion's
/// transaction; the resource lists [`SafeDelete`], and says what its
/// deletion answers, `#[resource(.., delete(answer = Consequences),
/// parameters(SafeDelete), hooks)]`:
///
/// ```ignore
/// # // from: examples/api/src/stations/views.rs#deleting
/// impl Writes for StationResource {
///     async fn deleting(ctx: &Ctx, id: StationId) -> Result<Deleted<Consequences>, ApiError> {
///         safe_delete::<StationResource>(ctx, id).await
///     }
/// }
/// ```
///
/// A row that refuses (`restrict`, `no_action`) makes it a 409 naming it,
/// tried or not. The form is a real Django application's (its `safe_delete`),
/// with table names where it gives Django's labels.
pub async fn safe_delete<R>(
    ctx: &crate::Ctx,
    id: zeste_query::KeyOf<R::Model>,
) -> Result<crate::resource::Deleted<Consequences>, crate::ApiError>
where
    R: crate::Resource + crate::parameters::Declares<SafeDelete>,
{
    let table = <R::Model as zeste_query::Model>::TABLE;
    let gone = cascade(&ctx.db, ctx.tables(), table, vec![id])
        .await
        .map_err(crate::resource::write_error)?;
    Ok(crate::resource::Deleted {
        body: gone,
        simulated: ctx.parameters::<SafeDelete>().doit != Some(Doit::Really),
    })
}
