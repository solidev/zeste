//! What `dbcheck` says of the lists without pagination
//! ([`unpaged_warnings`]): a table PostgreSQL estimates larger than the
//! most rows its list answers, whose unfiltered list is then refused.

use zeste_api::Application;
use zeste_db::Db;
use zeste_query::Value;

use super::Result;

/// A warning for each list without pagination (`pagination = none`) whose
/// table holds, as PostgreSQL estimates it (`pg_class.reltuples`), more
/// rows than its `max_rows`: its unfiltered list is a 400. An estimate,
/// wrong both ways, so a warning, never a failure; a table never analyzed
/// (no estimate) says nothing.
pub async fn unpaged_warnings(app: &Application, db: &Db) -> Result<Vec<String>> {
    let mut warnings = Vec::new();
    for (path, table, max) in app.unpaged_lists() {
        let estimated = estimated_rows(db, table).await?;
        if let Some(rows) = estimated.filter(|rows| *rows > max) {
            warnings.push(warning(path, table, max, rows));
        }
    }
    Ok(warnings)
}

/// PostgreSQL's estimate of `table`'s rows; `None` when it has none
/// (never analyzed) or the table does not exist (`dbcheck` says so
/// otherwise).
async fn estimated_rows(db: &Db, table: &str) -> Result<Option<u64>> {
    let rows: Vec<(Option<f64>,)> = db
        .query_sql(
            "SELECT reltuples::float8 FROM pg_class WHERE oid = to_regclass($1)",
            &[Value::Text(table.to_owned())],
        )
        .await?;
    let estimate = rows.into_iter().next().and_then(|(n,)| n);
    // -1: never vacuumed nor analyzed.
    Ok(estimate.filter(|n| *n >= 0.0).map(|n| n.round() as u64))
}

/// The warning's sentence.
fn warning(path: &str, table: &str, max: u64, rows: u64) -> String {
    format!(
        "warning: /{path} answers at most {} rows, and its table `{table}` holds about {}: \
         an unfiltered list is refused. Raise `max_rows`, or paginate it",
        thousands(max),
        thousands(rows)
    )
}

/// `1240` as `1,240`.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn thousands() {
        assert_eq!(super::thousands(7), "7");
        assert_eq!(super::thousands(500), "500");
        assert_eq!(super::thousands(1240), "1,240");
        assert_eq!(super::thousands(1_234_567), "1,234,567");
    }
}
