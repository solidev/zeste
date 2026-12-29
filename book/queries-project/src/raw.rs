#![allow(dead_code)]
//! queries/raw-sql.md

use network_models::Station;
use zeste::db::{Db, Error, Row};
use zeste::prelude::*;

use crate::show;

// ANCHOR: from-row
/// A row of a report: a struct of one's own.
#[derive(Debug)]
struct Busiest {
    code: String,
    departures: i64,
}

impl FromRow for Busiest {
    fn from_row(row: &Row, start: usize) -> Result<Self, Error> {
        Ok(Busiest {
            code: zeste::db::get(row, start)?,
            departures: zeste::db::get(row, start + 1)?,
        })
    }
}
// ANCHOR_END: from-row

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: query-sql
    let rows: Vec<(i64, String)> = db
        .query_sql(
            "SELECT id, name FROM network_station WHERE code = $1",
            &[SqlValue::Text("BRE".into())],
        )
        .await?;
    // ANCHOR_END: query-sql
    show::value("raw-query-sql", rows);

    // ANCHOR: model
    let stations: Vec<Station> = db
        .query_sql(
            "SELECT * FROM network_station WHERE id = $1",
            &[SqlValue::Int(3)],
        )
        .await?;
    // ANCHOR_END: model
    show::value(
        "raw-model",
        stations.iter().map(|s| &s.name).collect::<Vec<_>>(),
    );

    // ANCHOR: report
    let busiest: Vec<Busiest> = db
        .query_sql(
            "SELECT s.code, count(j.id) FROM network_station s
             LEFT JOIN timetable_journey j ON j.origin_id = s.id
             GROUP BY s.code ORDER BY count(j.id) DESC, s.code LIMIT 2",
            &[],
        )
        .await?;
    // ANCHOR_END: report
    show::rows("raw-report", busiest);

    // ANCHOR: cross
    // Every pairing of a driver and a train, for a rota to fill in: the
    // two tables have no relation, so the query layer cannot join them.
    let pairs: Vec<(String, String)> = db
        .query_sql(
            "SELECT d.name, t.number FROM fleet_driver d
             CROSS JOIN fleet_train t
             ORDER BY d.name, t.number",
            &[],
        )
        .await?;
    // ANCHOR_END: cross
    show::rows("raw-cross", pairs);

    let tx = db.begin().await?;
    let db = tx.db();
    // ANCHOR: execute-sql
    let changed: u64 = db
        .execute_sql(
            "UPDATE network_station SET platforms = platforms + $1 WHERE id = ANY($2)",
            &[SqlValue::Int(1), SqlValue::IntArray(vec![3, 4])],
        )
        .await?;
    // ANCHOR_END: execute-sql
    show::value("raw-execute-sql", changed);
    tx.rollback().await?;
    Ok(())
}
