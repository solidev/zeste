//! [`Db::check_json`]: the rows of each typed JSON column (`Json<T>`) read
//! as `T`, as the application will read them; those that are not one,
//! grouped by the place of the mistake and its reason.

use std::collections::BTreeMap;

use zeste_query::{ColumnDef, Table, Value};

use super::quote;
use crate::{Db, Error};

/// How many rows are read at a time.
const PAGE: i64 = 1000;
/// How many keys a reason names.
const KEYS_SAID: usize = 5;

/// A typed JSON column whose rows are not all its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotJson {
    /// The table.
    pub table: String,
    /// The column.
    pub column: String,
    /// The type its rows are read as (`ProviderMappingStats`).
    pub type_name: &'static str,
    /// How many rows were read.
    pub read: u64,
    /// The mistakes: the place (`storages_6m[]`) and the reason, how many
    /// rows, and the keys of some of them.
    pub reasons: Vec<(String, String, u64, Vec<String>)>,
}

impl NotJson {
    /// How many rows are not the type.
    pub fn rows(&self) -> u64 {
        self.reasons.iter().map(|r| r.2).sum()
    }
}

impl std::fmt::Display for NotJson {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let short = self.type_name.rsplit("::").next().unwrap_or(self.type_name);
        write!(
            f,
            "{}.{}: {} rows of {} are not a {short}",
            self.table,
            self.column,
            self.rows(),
            self.read
        )?;
        for (place, reason, rows, keys) in &self.reasons {
            let place = if place.is_empty() { "." } else { place };
            write!(
                f,
                "\n  {place}: {reason}   {rows} rows (keys {})",
                keys.join(", ")
            )?;
        }
        Ok(())
    }
}

impl Db {
    /// Each typed JSON column's rows read as its type ([`ColumnDef::json`]):
    /// those that are not one, by place and reason. Every row, in pages of
    /// the table's key, or the first `sample` rows of each column. A table
    /// or a column the database has not is passed over:
    /// [`Db::check_schema`] tells it.
    pub async fn check_json(
        &self,
        tables: &[Table],
        sample: Option<u64>,
    ) -> Result<Vec<NotJson>, Error> {
        let mut found = Vec::new();
        for table in tables {
            let typed: Vec<&ColumnDef> =
                table.columns.iter().filter(|c| c.json.is_some()).collect();
            let Some(key) = table.columns.iter().find(|c| c.primary_key) else {
                continue;
            };
            if typed.is_empty() {
                continue;
            }
            let actual = self.columns_of(table.name).await?;
            for column in typed {
                if actual.iter().any(|(name, _, _)| name == column.name)
                    && let Some(not) = self.check_column(table, key, column, sample).await?
                {
                    found.push(not);
                }
            }
        }
        Ok(found)
    }

    /// One column's rows, page by page.
    async fn check_column(
        &self,
        table: &Table,
        key: &ColumnDef,
        column: &ColumnDef,
        sample: Option<u64>,
    ) -> Result<Option<NotJson>, Error> {
        let Some(check) = column.json else {
            return Ok(None);
        };
        let sql = format!(
            "SELECT {key}::text, {col}::text FROM {table} \
             WHERE {col} IS NOT NULL AND ($1::text IS NULL OR {key} > CAST($1 AS {ty})) \
             ORDER BY {key} LIMIT $2",
            key = quote(key.name),
            col = quote(column.name),
            table = quote(table.name),
            ty = key.sql_type,
        );
        let mut reasons: BTreeMap<(String, String), (u64, Vec<String>)> = BTreeMap::new();
        let (mut last, mut read) = (Value::Null, 0u64);
        loop {
            let limit = match sample {
                Some(n) => PAGE.min(i64::try_from(n.saturating_sub(read)).unwrap_or(PAGE)),
                None => PAGE,
            };
            if limit == 0 {
                break;
            }
            let rows: Vec<(String, String)> =
                self.query_sql(&sql, &[last, Value::Int(limit)]).await?;
            for (row_key, text) in &rows {
                if let Err((place, reason)) = (check.read)(text) {
                    let seen = reasons.entry((place, reason)).or_default();
                    seen.0 += 1;
                    if seen.1.len() < KEYS_SAID {
                        seen.1.push(row_key.clone());
                    }
                }
            }
            read += rows.len() as u64;
            match rows.last() {
                Some((row_key, _)) if rows.len() as i64 == limit => {
                    last = Value::Text(row_key.clone())
                }
                _ => break,
            }
        }
        Ok((!reasons.is_empty()).then(|| NotJson {
            table: table.name.to_owned(),
            column: column.name.to_owned(),
            type_name: (check.type_name)(),
            read,
            reasons: reasons
                .into_iter()
                .map(|((place, reason), (rows, keys))| (place, reason, rows, keys))
                .collect(),
        }))
    }
}
