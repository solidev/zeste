//! Creating or updating one object: `get_or_create` and
//! `update_or_create`, by a unique (`ON CONFLICT`) and by columns
//! (Django's `SELECT` then write); behaviours and hooks on them.

mod common;

use booking_models::{Reservation, ReservationColumn, ReservationUnique};
use jiff::SignedDuration;
use network_models::{Line, LineColumn, LineUnique, Station, StationColumn, StationUnique};
use timetable_models::{Journey, JourneyColumn, JourneyId, JourneyUnique, Stop};
use zeste::prelude::*;
use zeste::testing::Test;

async fn station(db: &Db, code: &str) -> Station {
    db.first(&Query::<Station>::new().filter(Station::code().eq(code)))
        .await
        .unwrap()
        .unwrap()
}

async fn count<M: zeste::query::Model + zeste::query::Unscoped>(db: &Db) -> i64 {
    db.count(&Query::<M>::new()).await.unwrap()
}

#[zeste::test(seed = "../seed.sql")]
async fn by_a_unique(t: Test) {
    let db = t.db.clone();
    let brest = station(&db, "BRE").await;
    // Found: answered as the database has it, nothing written.
    let asked = Station {
        name: "Not written".into(),
        ..brest.clone()
    };
    let (found, created) = db.get_or_create(&asked, StationUnique::Code).await.unwrap();
    assert!(!created);
    assert_eq!((found.id, found.name.as_str()), (brest.id, "Brest"));

    // Not found: created from the object, a key of its own.
    let morlaix = Station {
        code: "MLX".into(),
        name: "Morlaix".into(),
        city: "Morlaix".into(),
        ..brest.clone()
    };
    let (row, created) = db
        .get_or_create(&morlaix, StationUnique::Code)
        .await
        .unwrap();
    assert!(created);
    assert!(row.id > brest.id);
    assert_eq!(count::<Station>(&db).await, 7);

    // Updated: the columns named, the others as they were.
    let changed = Station {
        name: "Morlaix Gare".into(),
        platforms: 3,
        city: "Not written".into(),
        ..morlaix.clone()
    };
    let (updated, created) = db
        .update_or_create(
            &changed,
            StationUnique::Code,
            &[StationColumn::Name, StationColumn::Platforms],
        )
        .await
        .unwrap();
    assert!(!created);
    assert_eq!(updated.id, row.id);
    assert_eq!(
        (
            updated.name.as_str(),
            updated.platforms,
            updated.city.as_str()
        ),
        ("Morlaix Gare", 3, "Morlaix")
    );
    // And created by the same statement when it is not there.
    let landerneau = Station {
        code: "LND".into(),
        ..changed
    };
    let (row, created) = db
        .update_or_create(&landerneau, StationUnique::Code, &[StationColumn::Name])
        .await
        .unwrap();
    assert!(created);
    assert_eq!(row.code, "LND");
    assert_eq!(count::<Station>(&db).await, 8);
}

/// Two tasks creating one row at once: one row, both answers agree, no
/// unique violation.
#[zeste::test(seed = "../seed.sql")]
async fn a_race_by_a_unique_makes_one_row(t: Test) {
    let db = t.db.clone();
    let brest = station(&db, "BRE").await;
    let new = Station {
        code: "RACE".into(),
        ..brest
    };
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let (db, new) = (db.clone(), new.clone());
            tokio::spawn(async move { db.get_or_create(&new, StationUnique::Code).await })
        })
        .collect();
    let mut answers = Vec::new();
    for task in tasks {
        answers.push(task.await.unwrap().unwrap());
    }
    assert_eq!(answers.iter().filter(|(_, created)| *created).count(), 1);
    assert!(answers.iter().all(|(row, _)| row.id == answers[0].0.id));
    let rows = db
        .count(&Query::<Station>::new().filter(Station::code().eq("RACE")))
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

/// `Tracking` stamps a row created; an update changes `updated` only.
#[zeste::test(seed = "../seed.sql")]
async fn behaviours_run(t: Test) {
    let db = t.db.clone();
    let line = Line {
        id: Id::new(0),
        code: "L9".into(),
        name: "Côte".into(),
        logo_id: None,
        created: jiff::Timestamp::UNIX_EPOCH,
        updated: jiff::Timestamp::UNIX_EPOCH,
        flags: Vec::new(),
        content_src: "*Brest*".into(),
        content_html: String::new(),
    };
    let (row, created) = db
        .update_or_create(&line, LineUnique::Code, &[LineColumn::Name])
        .await
        .unwrap();
    assert!(created);
    assert!(row.created > jiff::Timestamp::UNIX_EPOCH);
    assert_eq!(row.content_html, "<p><em>Brest</em></p>\n");
    let renamed = Line {
        name: "Côte des Légendes".into(),
        ..line
    };
    let (again, created) = db
        .update_or_create(&renamed, LineUnique::Code, &[LineColumn::Name])
        .await
        .unwrap();
    assert!(!created);
    assert_eq!(again.name, "Côte des Légendes");
    assert_eq!(again.created, row.created, "created is kept");
    assert!(again.updated >= row.updated);
}

/// A journey's hook moves its stops when its departure moves: run with
/// the row as it was, by a unique, partial or not.
#[zeste::test(seed = "../seed.sql")]
async fn hooks_run_on_an_update(t: Test) {
    let db = t.db.clone();
    let stop = || async {
        db.first(&Query::<Stop>::new().filter(Stop::journey_id().eq(JourneyId::new(1))))
            .await
            .unwrap()
            .unwrap()
            .arrives_at
            .unwrap()
    };
    let before = stop().await;
    let journey = db
        .first(&Query::<Journey>::new().filter(Journey::code().eq("J100")))
        .await
        .unwrap()
        .unwrap();
    let later = Journey {
        departs_at: journey.departs_at + SignedDuration::from_hours(1),
        arrives_at: journey.arrives_at + SignedDuration::from_hours(1),
        ..journey.clone()
    };
    let columns = [JourneyColumn::DepartsAt, JourneyColumn::ArrivesAt];
    let (_, created) = db
        .update_or_create(&later, JourneyUnique::Code, &columns)
        .await
        .unwrap();
    assert!(!created);
    assert_eq!(stop().await, before + SignedDuration::from_hours(1));
    // Found only: no hook, nothing moved.
    let (_, created) = db
        .get_or_create(&journey, JourneyUnique::Code)
        .await
        .unwrap();
    assert!(!created);
    assert_eq!(stop().await, before + SignedDuration::from_hours(1));
    // By the partial unique (a train's departure, but for a journey
    // cancelled): the same row.
    let (row, created) = db
        .update_or_create(
            &later,
            JourneyUnique::TrainIdDepartsAt,
            &[JourneyColumn::Status],
        )
        .await
        .unwrap();
    assert_eq!((row.id, created), (journey.id, false));
}

/// By columns: Django's lookup, `IS NULL` included; several rows are an
/// error that can be matched.
#[zeste::test(seed = "../seed.sql")]
async fn by_columns(t: Test) {
    let db = t.db.clone();
    let brest = station(&db, "BRE").await;
    let (found, created) = db
        .get_or_create(&brest, &[StationColumn::City, StationColumn::Opened])
        .await
        .unwrap();
    assert_eq!((found.id, created), (brest.id, false));
    let several = db
        .get_or_create(&brest, &[StationColumn::Status])
        .await
        .unwrap_err();
    assert!(
        matches!(several, zeste::db::Error::Multiple(_)),
        "{several}"
    );

    let moved = Station {
        code: "BRX".into(),
        platforms: 7,
        ..brest.clone()
    };
    let (row, created) = db
        .update_or_create(&moved, &[StationColumn::City], &[StationColumn::Platforms])
        .await
        .unwrap();
    assert_eq!(
        (row.id, row.platforms, row.code.as_str(), created),
        (brest.id, 7, "BRE", false)
    );
    let elsewhere = Station {
        code: "PLZ".into(),
        city: "Plouzané".into(),
        ..brest
    };
    let (row, created) = db
        .update_or_create(
            &elsewhere,
            &[StationColumn::City],
            &[StationColumn::Platforms],
        )
        .await
        .unwrap();
    assert!(created);
    assert_eq!(row.city, "Plouzané");
}

/// A NULL in a unique's column: never a conflict, so the row is matched
/// by the columns, `IS NULL` included.
#[zeste::test(seed = "../seed.sql")]
async fn a_null_in_a_unique(t: Test) {
    let db = t.db.clone();
    // The goods of reservation 4 have no seat.
    let freight = db
        .first(&Query::<Reservation>::new().filter(Reservation::code().eq("R0004")))
        .await
        .unwrap()
        .unwrap();
    let again = Reservation {
        code: "R0099".into(),
        ..freight.clone()
    };
    let (row, created) = db
        .update_or_create(
            &again,
            ReservationUnique::JourneyIdWagonIdSeat,
            &[ReservationColumn::Code],
        )
        .await
        .unwrap();
    assert_eq!(
        (row.id, created, row.code.as_str()),
        (freight.id, false, "R0099")
    );
    assert_eq!(count::<Reservation>(&db).await, 5);
}
