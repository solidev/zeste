//! Writes: filtered through a relation, the last seat booked once, keys
//! made by zeste or by the database.

use super::*;

/// An update or a delete whose filter follows a relation: asked by the
/// rows' keys, it changes the rows a select with the same filter reads.
#[zeste::test(seed = "../../seed.sql")]
async fn writes_filtered_through_a_relation(t: Test) {
    let db = t.db.clone();
    let in_brittany = || Station::region().parent().name().eq("Bretagne");
    let there = db
        .count(&Query::<Station>::new().filter(in_brittany()))
        .await
        .unwrap();
    assert!(there > 0);
    let all = db.count(&Query::<Station>::new()).await.unwrap();
    assert!(there < all);

    let renamed = Update::<Station>::new()
        .set(Station::city(), "Breizh".to_owned())
        .filter(in_brittany());
    assert_eq!(db.execute(&renamed).await.unwrap(), there as u64);
    let breizh = Query::<Station>::new().filter(Station::city().eq("Breizh"));
    assert_eq!(db.count(&breizh).await.unwrap(), there);

    // The same filter on a delete; rolled back with its transaction, the
    // stations being referenced by other rows or not.
    let tx = db.begin().await.unwrap();
    let gone = Delete::<Station>::new().filter(in_brittany());
    match tx.db().delete(&gone).await {
        Ok(deleted) => assert_eq!(deleted, there as u64),
        // A station something still points at: the statement ran, and
        // the database refused it for the data, not for its shape.
        Err(error) => assert!(
            !error.to_string().contains("through the relation"),
            "{error}"
        ),
    }
}

#[zeste::test(schema, seed = "../../seed.sql")]
async fn the_last_seat_is_booked_once(t: Test) {
    use sample::ops::booking::{Refused, Request, check};

    let db = t.db.clone();
    // Eight callers race for the same seat: the lock on the journey lets
    // exactly one through, the others find the seat taken.
    async fn book(db: Db, n: i64) -> Result<(), Refused> {
        let request = Request {
            journey: Id::new(1),
            wagon: Id::new(2),
            passenger: Some(sample::seed::passenger(3)),
            goods: None,
            seat: Some(2),
        };
        let tx = db.begin().await?;
        check(tx.db(), request).await?;
        let insert = Insert::<Reservation>::new()
            .value(Reservation::code(), format!("RACE{n}"))
            .value(Reservation::journey_id(), request.journey)
            .value(Reservation::wagon_id(), request.wagon)
            .value(Reservation::passenger_id(), request.passenger)
            .value(Reservation::seat(), request.seat);
        tx.db().insert(&insert).await?;
        tx.commit().await?;
        Ok(())
    }
    let attempts: Vec<_> = (0..8).map(|n| tokio::spawn(book(db.clone(), n))).collect();
    let (mut booked, mut taken) = (0, 0);
    for attempt in attempts {
        match attempt.await.expect("task") {
            Ok(()) => booked += 1,
            Err(Refused::SeatTaken) => taken += 1,
            Err(other) => panic!("unexpected: {other}"),
        }
    }
    assert_eq!((booked, taken), (1, 7));

    // Cancelling is once too.
    let cancelled = sample::ops::booking::cancel(&db, sample::seed::reservation(1))
        .await
        .unwrap();
    assert_eq!(cancelled.status, ReservationStatus::Cancelled);
    assert!(matches!(
        sample::ops::booking::cancel(&db, sample::seed::reservation(1)).await,
        Err(Refused::AlreadyCancelled)
    ));
    assert!(matches!(
        sample::ops::booking::cancel(&db, sample::seed::reservation(9)).await,
        Err(Refused::NotFound)
    ));
}

#[zeste::test(seed = "../../seed.sql")]
async fn uuid_keys_made_by_zeste_or_by_the_database(t: Test) {
    let db = t.db.clone();
    let note = |text: &str| {
        Insert::<sample::network::Note>::new()
            .value(sample::network::Note::text(), text)
            .value(sample::network::Note::station_id(), Id::new(1))
    };
    // By zeste, the default: a version 7, ordered by time.
    let first = db.insert(&note("first")).await.unwrap();
    let second = db.insert(&note("second")).await.unwrap();
    assert_eq!(first.id.raw().get_version_num(), 7);
    assert!(first.id < second.id);
    // By the database, when the application says so: `gen_random_uuid()`.
    db.set_uuid_keys(zeste::query::UuidKeys::Database);
    let third = db.insert(&note("third")).await.unwrap();
    assert_eq!(third.id.raw().get_version_num(), 4);
    // A key the insert gives is kept, whoever makes the others.
    let given = zeste::db::types::Uuid::now_v7();
    let fourth = db
        .insert(&note("fourth").value(sample::network::Note::id(), Id::new(given)))
        .await
        .unwrap();
    assert_eq!(fourth.id, given);
}

/// `insert_keyed` answers the key as the model holds it: a note's
/// `NoteId` (a uuid), an operator's `OperatorId` (a text it was given).
#[zeste::test(seed = "../../seed.sql")]
async fn insert_keyed_answers_the_models_key(t: Test) {
    let db = t.db.clone();
    use sample::network::{Note, NoteId, Operator, OperatorId};
    let (key, note): (NoteId, Note) = db
        .insert_keyed(
            &Insert::<Note>::new()
                .value(Note::text(), "keyed")
                .value(Note::station_id(), Id::new(1)),
        )
        .await
        .unwrap();
    assert_eq!(key, note.id);
    assert_eq!(key.raw().get_version_num(), 7);
    let (key, operator): (OperatorId, Operator) = db
        .insert_keyed(
            &Insert::<Operator>::new()
                .value(Operator::code(), "KEYED")
                .value(Operator::name(), "Keyed"),
        )
        .await
        .unwrap();
    assert_eq!(key, "KEYED".to_owned());
    assert_eq!(operator.code, key);
    // An identity key, typed.
    let (key, train): (TrainId, Train) = db
        .insert_keyed(
            &Insert::<Train>::new()
                .value(Train::number(), "KEY1")
                .value(Train::name(), "Keyed")
                .value(Train::kind(), "passenger")
                .value(Train::depot_id(), Id::new(1)),
        )
        .await
        .unwrap();
    assert_eq!(key, train.id);
}
