//! One row of a query: `first` and `last` (the query's order, else the
//! key), `latest` and `earliest` (by a path, nulls last).

use super::*;

/// The ids of a row each answer gives, `None` when there is none.
fn id(station: Option<Station>) -> Option<i64> {
    station.map(|s| s.id.into_raw())
}

#[zeste::test(seed = "../../seed.sql")]
async fn first_and_last_order_by_the_key(t: Test) {
    let db = t.db.clone();
    let open = Query::<Station>::new().filter(Station::status().eq("open"));
    assert_eq!(id(db.first(&open).await.unwrap()), Some(1));
    assert_eq!(id(db.last(&open).await.unwrap()), Some(6));
    // The query's own order is kept, or reversed.
    let by_name = open.clone().order_by([Station::name().asc()]);
    assert_eq!(id(db.first(&by_name).await.unwrap()), Some(3));
    assert_eq!(id(db.last(&by_name).await.unwrap()), Some(5));
    // No row, no answer.
    let none = open.filter(Station::code().eq("XXX"));
    assert_eq!(id(db.first(&none).await.unwrap()), None);
    assert_eq!(id(db.last(&none).await.unwrap()), None);
}

#[zeste::test(seed = "../../seed.sql")]
async fn latest_and_earliest_leave_nulls_out(t: Test) {
    let db = t.db.clone();
    let all = Query::<Station>::new().order_by([Station::name().asc()]);
    // Three stations have no opening date: none is the latest.
    let latest = db.latest(&all, |s| s.opened()).await.unwrap();
    assert_eq!(id(latest), Some(6));
    let earliest = db.earliest(&all, |s| s.opened()).await.unwrap();
    assert_eq!(id(earliest), Some(1));
    // Through a relation to one, and by two paths.
    let latest = db
        .latest(&all, |s| (s.region().name(), s.id()))
        .await
        .unwrap();
    let names = db
        .rows(
            &Query::<Region>::new()
                .select(Region::name())
                .order_by([Region::name().desc()]),
        )
        .await
        .unwrap();
    let region = db
        .first(&Query::<Region>::new().filter(Region::name().eq(names[0].0.clone())))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(latest.unwrap().region_id, region.id);
}
