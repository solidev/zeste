//! The query layer on PostgreSQL, with the railway's models: reading,
//! relations (also between crates), trees, aggregates, loaders, unions,
//! locks. (See `common/mod.rs` for the environment variable.)
//!
//! The helpers and the first reads are here; in `db/`: trees, reading
//! more than rows, writes, values at their width.

mod common;

use zeste::testing::Test;

use std::collections::HashMap;

// The relations a domain gives the models of another are traits of the
// crate that declares them.
use sample::accounts::{Group, USER_GROUPS, User};
use sample::booking::{JourneyReservations as _, Reservation, ReservationStatus};
use sample::fleet::{Train, TrainId, Wagon};
use sample::network::{Region, RegionId, Station, StationColumn, StationId};
use sample::network_shared::relations::{
    StationManager as _, StationPathManager as _, UserManagedStations as _,
};
use sample::timetable::{Journey, StationDepartures as _, Stop};
use zeste::prelude::*;
use zeste::query::{Null, func};

fn grouped<K: Into<i64> + Copy, I: Into<i64>, T>(
    rows: &HashMap<K, Vec<T>>,
    id_of: impl Fn(&T) -> I,
) -> Vec<(i64, Vec<i64>)> {
    let mut out: Vec<(i64, Vec<i64>)> = rows
        .iter()
        .map(|(k, v)| ((*k).into(), v.iter().map(|t| id_of(t).into()).collect()))
        .collect();
    out.sort();
    out
}

/// The ids a query on stations gives, in order.
async fn stations(db: &Db, query: Query<Station>) -> Vec<i64> {
    let select = query
        .select(Station::id().raw())
        .order_by([Station::id().asc()]);
    let rows = db.rows(&select).await.unwrap();
    rows.into_iter().map(|row| row.0).collect()
}

#[zeste::test(seed = "../seed.sql")]
async fn models_are_decoded(t: Test) {
    let db = t.db.clone();
    let all = db
        .all(&Query::<Station>::new().order_by([Station::id().asc()]))
        .await
        .unwrap();
    assert_eq!(all.len(), 6);
    assert_eq!(all[0].name, "Paris Montparnasse");
    // An array, a date, and nullable columns as Options.
    assert_eq!(all[0].services, vec!["wifi", "lift", "bikes"]);
    assert_eq!(all[0].opened, "1840-09-10".parse().ok());
    assert!(all[3].services.is_empty());
    assert_eq!((all[2].opened, all[2].manager_id), (None, None));
    let journey = db
        .first(&Query::<Journey>::new().filter(Journey::code().eq("J400")))
        .await
        .unwrap()
        .expect("J400");
    assert_eq!(journey.driver_id, None);
    assert_eq!(journey.departs_at.to_string(), "2030-05-02T09:00:00Z");
    // Columns of several tables as tuples: the joins follow the paths.
    let select = Query::<Journey>::new()
        .select((
            Journey::code(),
            Journey::origin().city(),
            Journey::destination().region().name(),
            Journey::train().depot().code(),
        ))
        .order_by([Journey::id().asc()])
        .limit(2);
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(
        rows,
        vec![
            (
                "J100".into(),
                "Paris".into(),
                "Finistère".into(),
                "PAR".into()
            ),
            (
                "J200".into(),
                "Rennes".into(),
                "Occitanie".into(),
                "REN".into()
            ),
        ]
    );
}

#[zeste::test(seed = "../seed.sql")]
async fn relations_between_crates(t: Test) {
    let db = t.db.clone();
    // A station's manager is a user, of a crate above the stations': the
    // relation is declared there, and followed like any other.
    let managed_by = |name: &str| Station::manager().username().eq(name);
    assert_eq!(
        stations(&db, Query::new().filter(managed_by("sam"))).await,
        vec![1, 2]
    );
    // And back: the users who manage an open station.
    let managers = Query::<User>::new()
        .filter(User::managed_stations().any(|s| s.status().eq("open")))
        .select(User::username());
    let rows = db.rows(&managers).await.unwrap();
    assert_eq!(rows, vec![("sam".to_owned(),)]);
    // Further: the journeys that leave from a station sam manages.
    let journeys = Query::<Journey>::new()
        .filter(Journey::origin().manager().username().eq("sam"))
        .select(Journey::id().raw())
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&journeys).await.unwrap();
    assert_eq!(rows, vec![(1,), (2,), (4,)]);
    // A model that points twice to another gives it two relations back.
    let busy = Query::new().filter(Station::departures().count().ge(2));
    assert_eq!(stations(&db, busy).await, vec![1]);
    // Through a many relation, a filter is an EXISTS: no row is repeated.
    let reserved = Query::<Journey>::new()
        .filter(Journey::reservations().any(|r| r.status().eq(ReservationStatus::Booked)));
    assert_eq!(db.count(&reserved).await.unwrap(), 2);
}

#[zeste::test(seed = "../seed.sql")]
async fn exclude_is_not_a_negated_filter(t: Test) {
    let db = t.db.clone();
    // Stations 3 to 6 have no manager: whether their manager is sam is
    // unknown.
    let sams = || Station::manager().username().eq("sam");
    // Excluded: the stations that match. Kept: every other one.
    assert_eq!(
        stations(&db, Query::new().exclude(sams())).await,
        vec![3, 4, 5, 6]
    );
    // Plain SQL: only the stations whose manager is known not to be sam.
    assert_eq!(
        stations(&db, Query::new().filter(!sams())).await,
        Vec::<i64>::new()
    );
    // The count ignores the order and the page.
    let q = Query::<Station>::new()
        .filter(Station::status().eq("open"))
        .order_by([Station::code().desc()])
        .limit(1);
    assert_eq!(db.count(&q).await.unwrap(), 5);
    assert_eq!(db.all(&q).await.unwrap().len(), 1);
}

/// The keys a select of keys gives, sorted.
async fn keys(db: &Db, select: impl Into<zeste::query::Select>) -> Vec<i64> {
    let mut rows: Vec<(i64,)> = db.rows(&select.into()).await.unwrap();
    rows.sort();
    rows.dedup();
    rows.into_iter().map(|r| r.0).collect()
}

#[path = "db/trees.rs"]
mod trees;

#[path = "db/reading.rs"]
mod reading;

#[path = "db/one_row.rs"]
mod one_row;

#[path = "db/writing.rs"]
mod writing;

#[path = "db/values.rs"]
mod values;

#[path = "db/expressions.rs"]
mod expressions;
