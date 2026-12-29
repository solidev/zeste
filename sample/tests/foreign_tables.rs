//! Tables no model describes (`Table::foreign`): what a deletion does to
//! them, what refuses it, and what `dbcheck` checks of them.
//!
//! The tables are made here, after the sample's migrations: tables of
//! "another application" pointing to the sample's, with keys that do
//! nothing (`NO ACTION`), as Django's do.

mod common;

use timetable_models::{Journey, JourneyId};
use zeste::db::Error;
use zeste::prelude::*;
use zeste::schema::{ColumnDef, OnDelete, Table};

/// A note on a journey (goes with it), on a stop (does not refuse when
/// it goes with the journey too), about a station (emptied); its tags go
/// with it. A lock on a passenger refuses the passenger's deletion.
const OTHER_APPLICATION: &str = "
    CREATE TABLE ext_note (
        note_id bigint PRIMARY KEY,
        journey_id bigint NOT NULL REFERENCES timetable_journey (id),
        stop_id bigint REFERENCES timetable_stop (id),
        station_id bigint REFERENCES network_station (id));
    CREATE TABLE ext_tag (
        id bigint PRIMARY KEY,
        note_id bigint NOT NULL REFERENCES ext_note (note_id));
    CREATE TABLE ext_lock (
        id bigint PRIMARY KEY,
        passenger_id uuid NOT NULL REFERENCES booking_passenger (id));
    INSERT INTO ext_note VALUES (1, 1, 1, 4), (2, 2, NULL, 4), (3, 2, NULL, NULL);
    INSERT INTO ext_tag VALUES (1, 1), (2, 1), (3, 3);
    INSERT INTO ext_lock VALUES (1, '00000000-0000-7000-8000-000000000103');
";

static FOREIGN: &[Table] = &[
    Table::foreign(
        "ext_note",
        "note_id",
        &[
            ColumnDef::key("journey_id", "timetable_journey", OnDelete::Cascade),
            ColumnDef::key("stop_id", "timetable_stop", OnDelete::Restrict),
            ColumnDef::key("station_id", "network_station", OnDelete::SetNull),
        ],
    ),
    Table::foreign(
        "ext_tag",
        "id",
        &[ColumnDef::key("note_id", "ext_note", OnDelete::Cascade).to("note_id")],
    ),
    Table::foreign(
        "ext_lock",
        "id",
        &[ColumnDef::key("passenger_id", "booking_passenger", OnDelete::Restrict).of_type("uuid")],
    ),
];

async fn with_other_application(schema: &str) -> Option<(Db, Vec<Table>)> {
    let db = common::seeded(schema).await?;
    db.batch_execute(OTHER_APPLICATION).await.unwrap();
    let app = sample::app().foreign_tables(FOREIGN.to_vec());
    Some((db, app.tables()))
}

async fn count(db: &Db, sql: &str) -> i64 {
    let rows: Vec<(i64,)> = db.query_sql(sql, &[]).await.unwrap();
    rows[0].0
}

#[tokio::test]
async fn a_deletion_walks_the_foreign_tables() {
    let Some((db, tables)) = with_other_application("foreign_walk").await else {
        return;
    };
    // Journey 1: its stop and reservations (models), its note (foreign,
    // cascade) and the note's tags (on from it). The note's `restrict`
    // key to the stop does not refuse: the stop and the note both go.
    let journey = db
        .first(&Query::<Journey>::new().filter(Journey::id().eq(JourneyId::new(1))))
        .await
        .unwrap()
        .unwrap();
    let gone = journey.delete_cascade(&db, &tables).await.unwrap();
    let detail = |t: &str| gone.details.iter().find(|(n, _)| *n == t).map(|(_, n)| *n);
    assert_eq!(detail("ext_note"), Some(1), "{gone:?}");
    assert_eq!(detail("ext_tag"), Some(2), "{gone:?}");
    assert_eq!(detail("timetable_stop"), Some(1), "{gone:?}");
    assert_eq!(count(&db, "SELECT count(*) FROM ext_tag").await, 1);

    // Station 4 (Quimper): nothing of the models; two notes about it are
    // emptied, not deleted.
    let gone = zeste::api::delete::cascade(&db, &tables, "network_station", vec![4])
        .await
        .unwrap();
    assert_eq!(gone.details, [("network_station", 1)]);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM ext_note WHERE station_id IS NULL"
        )
        .await,
        2
    );
}

#[tokio::test]
async fn a_foreign_row_refuses_a_deletion() {
    let Some((db, tables)) = with_other_application("foreign_refuse").await else {
        return;
    };
    // Zoé (passenger 3) is locked: refused, naming the key, and nothing
    // done (her reservation is still there).
    let refused = zeste::api::delete::cascade(
        &db,
        &tables,
        "booking_passenger",
        vec![sample::seed::passenger(3)],
    )
    .await
    .unwrap_err();
    let Error::Referenced { table, by } = &refused else {
        panic!("{refused}");
    };
    assert_eq!(
        (table.as_str(), by.as_str()),
        ("booking_passenger", "ext_lock.passenger_id")
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM booking_reservation WHERE passenger_id = '00000000-0000-7000-8000-000000000103'"
        )
        .await,
        1
    );
    // The API's answer: a 409 that says which key.
    let answer = zeste::api::resource::write_error(refused);
    assert_eq!(answer.status(), 409);
    assert_eq!(answer.body()["referenced_by"], "ext_lock.passenger_id");

    // Without the foreign tables, the database refuses (its key), as a
    // constraint: zeste did not know.
    let models = sample::app().schema();
    let refused = zeste::api::delete::cascade(
        &db,
        &models,
        "booking_passenger",
        vec![sample::seed::passenger(3)],
    )
    .await
    .unwrap_err();
    assert!(refused.constraint().is_some(), "{refused}");
}

#[tokio::test]
async fn dbcheck_checks_the_foreign_tables() {
    let Some((db, _)) = with_other_application("foreign_check").await else {
        return;
    };
    assert_eq!(db.check_foreign(FOREIGN).await.unwrap(), []);
    // A table that is not there, a column that is not, a key that is not
    // one.
    static WRONG: &[Table] = &[
        Table::foreign("ext_gone", "id", &[]),
        Table::foreign(
            "ext_tag",
            "id",
            &[
                ColumnDef::key("label_id", "ext_label", OnDelete::Cascade),
                ColumnDef::key("note_id", "timetable_stop", OnDelete::Cascade),
            ],
        ),
    ];
    let differences: Vec<String> = db
        .check_foreign(WRONG)
        .await
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(differences.len(), 3, "{differences:#?}");
    assert!(differences[0].contains("ext_gone"), "{differences:#?}");
    assert!(differences[1].contains("label_id"), "{differences:#?}");
    assert!(differences[2].contains("note_id"), "{differences:#?}");
}
