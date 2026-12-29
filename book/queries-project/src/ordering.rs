//! queries/ordering.md

use network_models::Station;
use timetable_models::StationDepartures as _;
use zeste::db::Db;
use zeste::prelude::*;

use crate::show;

macro_rules! ordered {
    ($db:expr, $name:expr, $q:expr) => {{
        let q: Query<Station> = $q;
        show::order($name, q.to_sql());
        let ids = $db.rows(&q.select(Station::id())).await?;
        show::value($name, ids.into_iter().map(|(id,)| id).collect::<Vec<_>>());
    }};
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: order-by
    let by_city = Query::<Station>::new().order_by([Station::city().asc(), Station::name().desc()]);
    // ANCHOR_END: order-by
    ordered!(db, "ordering-order-by", by_city);
    // ANCHOR: reorder
    let replaced = Query::<Station>::new()
        .order_by([Station::city().asc()])
        .reorder([Station::platforms().desc()]);
    // ANCHOR_END: reorder
    ordered!(db, "ordering-reorder", replaced);
    // ANCHOR: relation
    // through a relation: joined like a filter
    let by_region =
        Query::<Station>::new().order_by([Station::region().name().asc(), Station::id().asc()]);
    // ANCHOR_END: relation
    ordered!(db, "ordering-relation", by_region);
    // ANCHOR: expression
    // an expression
    let computed = Query::<Station>::new().order_by([(Station::platforms() * 2 - 1).desc()]);
    // ANCHOR_END: expression
    ordered!(db, "ordering-expression", computed);
    // ANCHOR: aggregate
    // an aggregate of a many relation: the number of departures
    let busiest = Query::<Station>::new()
        .order_by([Station::departures().count().desc(), Station::id().asc()]);
    // ANCHOR_END: aggregate
    ordered!(db, "ordering-aggregate", busiest);
    // ANCHOR: nulls
    let by_opening = Query::<Station>::new().order_by([Station::opened().asc()]);
    // ANCHOR_END: nulls
    ordered!(db, "ordering-nulls", by_opening);
    // ANCHOR: page
    let page = Query::<Station>::new()
        .order_by([Station::city().asc(), Station::name().desc()])
        .offset(2)
        .limit(2);
    // ANCHOR_END: page
    ordered!(db, "ordering-page", page);
    // ANCHOR: distinct-on
    // the station of each region with the most platforms
    let busiest_per_region = Query::<Station>::new()
        .distinct_on(Station::region_id())
        .order_by([Station::region_id().asc(), Station::platforms().desc()]);
    // ANCHOR_END: distinct-on
    ordered!(db, "ordering-distinct-on", busiest_per_region);
    // ANCHOR: distinct-on-refused
    let wrong = Query::<Station>::new()
        .distinct_on(Station::region_id())
        .order_by([Station::platforms().desc()]);
    // ANCHOR_END: distinct-on-refused
    show::refused("ordering-distinct-on-refused", wrong.to_sql().unwrap_err());
    Ok(())
}
