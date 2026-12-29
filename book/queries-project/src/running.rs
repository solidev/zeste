//! queries/running.md

use network_models::{Station, StationColumn};
use timetable_models::Journey;
use zeste::db::Db;
use zeste::prelude::*;

use crate::show;

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: all
    let stations: Vec<Station> = db.all(&Query::<Station>::new()).await?;
    // ANCHOR_END: all
    show::value("running-all", stations.len());

    // ANCHOR: first
    let paris: Option<Station> = db
        .first(&Query::<Station>::new().filter(Station::code().eq("PAR")))
        .await?;
    // ANCHOR_END: first
    show::value("running-first", paris.map(|s| s.name));
    show::sql(
        "running-first",
        Query::<Station>::new()
            .filter(Station::code().eq("PAR"))
            .for_first()
            .to_sql(),
    );

    // ANCHOR: last
    let open = Query::<Station>::new().filter(Station::status().eq("open"));
    let first = db.first(&open).await?; // the smallest key
    let last = db.last(&open).await?; // the largest key
    // ANCHOR_END: last
    show::value(
        "running-last",
        (first.map(|s| s.name), last.map(|s| s.name)),
    );
    show::order("running-last", open.clone().for_last().to_sql());

    // ANCHOR: latest
    let newest = db.latest(&open, |s| s.opened()).await?;
    let oldest = db.earliest(&open, |s| s.opened()).await?;
    // ANCHOR_END: latest
    show::value(
        "running-latest",
        (newest.map(|s| s.name), oldest.map(|s| s.name)),
    );
    show::order(
        "running-latest",
        open.clone().for_extreme(Station::opened(), true).to_sql(),
    );

    // ANCHOR: count
    let open: i64 = db
        .count(&Query::<Station>::new().filter(Station::status().eq("open")))
        .await?;
    // ANCHOR_END: count
    show::value("running-count", open);

    // ANCHOR: count-page
    let q = Query::<Station>::new()
        .filter(Station::status().eq("open"))
        .order_by([Station::name().asc()])
        .limit(2);
    let all_of_them = db.count(&q).await?; // not 2
    // ANCHOR_END: count-page
    show::value("running-count-page", all_of_them);
    show::sql("running-count-page", q.count().to_sql());

    // ANCHOR: rows
    let query = Query::<Journey>::new()
        .select((Journey::code(), Journey::origin().city()))
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: rows
    show::rows("running-rows", rows);

    // ANCHOR: partial
    let query = Query::<Station>::new()
        .order_by([Station::id().asc()])
        .limit(2);
    let mut light = db
        .all_partial(&query, (Station::id(), Station::name()))
        .await?;
    let station = &mut light[0]; // a Partial<Station>
    let name = &station.name; // read as its model
    // ANCHOR_END: partial
    show::value("running-partial", (station.id, name, station.present()));

    // The writes, in a transaction that is dropped.
    // ANCHOR: chunks
    let running = Query::<Journey>::new().filter(Journey::status().ne("cancelled"));
    let mut chunks = db.chunks(&running, 2);
    let mut read = Vec::new();
    while let Some(journeys) = chunks.next().await? {
        // `journeys`: two at most, in the order of the key. The database
        // is free here: write, load relations, call another service.
        read.push(journeys.iter().map(|j| j.code.clone()).collect::<Vec<_>>());
    }
    // ANCHOR_END: chunks
    show::rows("running-chunks", read);
    // The second chunk's statement: after the key 2.
    let next = running.chunk(Some(SqlValue::Int(2)), 2);
    show::sql(
        "running-chunks",
        next.and_then(|s| s.render(&zeste::query::dialect::Postgres)),
    );

    let tx = db.begin().await?;
    let db = tx.db();
    let mut light = db
        .all_partial(&query, (Station::id(), Station::name()))
        .await?;
    let station = &mut light[0];
    // ANCHOR: partial-refused
    let refused = station.update(db, &[StationColumn::City]).await;
    // ANCHOR_END: partial-refused
    show::value(
        "running-partial-refused",
        refused.map_err(|e| e.to_string()),
    );
    // ANCHOR: partial-update
    station.change(|s| s.name = "Paris Montparnasse 1-2".into());
    station.update(db, &[StationColumn::Name]).await?; // a column it read
    // ANCHOR_END: partial-update
    // ANCHOR: partial-complete
    let whole: Station = light.remove(0).complete(db).await?;
    // ANCHOR_END: partial-complete
    show::value("running-partial-complete", (&whole.name, &whole.city));
    tx.rollback().await?;
    Ok(())
}
