//! An identity set past the keys written by hand, so that the next row the
//! application inserts gets a key of its own.

use zeste_query::{ColumnDef, Value};

use super::q;
use crate::{Db, Error};

/// The identity of `table`'s `key` set past its largest value; left alone
/// when it is there already, and for a key that has none.
pub(crate) async fn identity_past(
    db: &Db,
    table: &str,
    key: &str,
    columns: &[ColumnDef],
) -> Result<(), Error> {
    let column = columns.iter().find(|c| c.name == key);
    if !column.is_some_and(|c| matches!(c.sql_type, "bigint" | "integer" | "smallint")) {
        return Ok(());
    }
    // Never back: the keys of rows deleted since are not given again.
    let sql = format!(
        "SELECT setval(seq, largest) FROM (SELECT pg_get_serial_sequence($1, $2) AS seq, \
         (SELECT max({pk}) FROM {t}) AS largest) AS s \
         WHERE seq IS NOT NULL AND largest >= 1 \
         AND largest > COALESCE(pg_sequence_last_value(CAST(seq AS regclass)), 0)",
        t = q(table),
        pk = q(key)
    );
    let params = [Value::Text(q(table)), Value::Text(key.to_owned())];
    let _: Vec<(i64,)> = db.query_sql(&sql, &params).await?;
    Ok(())
}
