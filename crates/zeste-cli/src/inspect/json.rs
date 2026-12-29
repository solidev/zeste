//! `zeste inspect json TABLE.COLUMN`: a draft of the type a JSON column's
//! rows are, to hold in a `Json<T>`.
//!
//! - `shape.rs`: what the rows hold, merged value by value (`Shape`);
//! - `draft.rs`: the Rust it is written as: one struct per object, a
//!   field per key (`Option` when some rows lack it), a map when the keys
//!   are many and their values alike, the counts as doc comments.

mod draft;
mod shape;

use std::process::ExitCode;

use crate::{InspectArgs, Result};

/// The draft of `TABLE.COLUMN`'s type, printed.
pub(super) fn run(args: &InspectArgs, column: &str) -> Result<ExitCode> {
    let Some((table, name)) = column.split_once('.') else {
        return Err(format!("`{column}`: give the column as TABLE.COLUMN").into());
    };
    let url = super::database_url_from_env(&args.schema)?;
    let values = rows(&url, table, name, args.sample)?;
    let mut shape = shape::Shape::default();
    for value in &values {
        shape.add(value);
    }
    print!("{}", draft::draft(table, name, &shape, values.len()));
    Ok(ExitCode::SUCCESS)
}

/// The column's values that are not `NULL`, all or the first `sample`.
fn rows(
    url: &str,
    table: &str,
    column: &str,
    sample: Option<u64>,
) -> Result<Vec<serde_json::Value>> {
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let limit = sample.map_or_else(String::new, |n| format!(" LIMIT {n}"));
    let sql = format!(
        "SELECT {col}::jsonb::text FROM {table} WHERE {col} IS NOT NULL{limit}",
        col = quote(column),
        table = quote(table),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let texts: Vec<(String,)> = runtime.block_on(async {
        let db = zeste_db::Db::connect(url)?;
        db.query_sql(&sql, &[]).await
    })?;
    texts
        .into_iter()
        .map(|(text,)| Ok(serde_json::from_str(&text)?))
        .collect()
}
