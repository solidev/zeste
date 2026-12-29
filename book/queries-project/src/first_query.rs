//! queries/first-query.md

// ANCHOR: uses
use network_models::Station;
use zeste::prelude::*;
// ANCHOR_END: uses
use zeste::db::Db;

use crate::show;

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: open
    let open = Query::<Station>::new()
        .filter(Station::status().eq("open"))
        .order_by([Station::name().asc()])
        .limit(20);

    let stations: Vec<Station> = db.all(&open).await?;
    let first: Option<Station> = db.first(&open).await?;
    let how_many: i64 = db.count(&open).await?;
    // ANCHOR_END: open
    show::sql("first-open", open.to_sql());
    show::rows("first-open", stations.iter().map(|s| (s.id, &s.name)));
    show::value("first-first", first.map(|s| s.name));
    show::value("first-count", how_many);

    // ANCHOR: lazy
    let q = Query::<Station>::new().filter(Station::city().eq("Paris")); // nothing runs
    let q = q.order_by([Station::name().asc()]); // still nothing
    let rows = db.all(&q).await?; // one query, here
    // ANCHOR_END: lazy
    show::rows("first-lazy", rows.iter().map(|s| &s.name));

    // ANCHOR: to-sql
    let sql = open.to_sql()?;
    println!("{}", sql.text); // the SQL
    println!("{:?}", sql.params); // [Text("open")]
    // ANCHOR_END: to-sql
    Ok(())
}
