//! Writing many rows: `bulk_create` (failing, ignoring or updating on a
//! unique) and `bulk_update`, each column sent as one array (`unnest`),
//! the rows cut into batches run in one transaction.

mod common;

use network_models::{Line, Station, StationColumn, StationUnique};
use zeste::db::geo::Point;
use zeste::db::types::File;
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

/// A station of this code, after `model`'s other columns.
fn new_station(model: &Station, code: &str) -> Station {
    Station {
        code: code.into(),
        name: format!("Station {code}"),
        ..model.clone()
    }
}

/// A line of this code, its behaviours' columns left to them.
fn line(code: String) -> Line {
    Line {
        id: Id::new(0),
        name: format!("Line {code}"),
        code,
        logo_id: None,
        created: jiff::Timestamp::UNIX_EPOCH,
        updated: jiff::Timestamp::UNIX_EPOCH,
        flags: vec!["night".into()],
        content_src: "*Line*".into(),
        content_html: String::new(),
    }
}

/// Every kind of column goes through its array and back: text with what
/// an array's text escapes, a date, a time, a file, a geography, a NULL;
/// the rows answered in the order given, keys and defaults included.
#[zeste::test(seed = "../seed.sql")]
async fn bulk_create_keeps_values_and_order(t: Test) {
    let db = t.db.clone();
    let brest = station(&db, "BRE").await;
    let odd = Station {
        name: r#"a "quoted", {braced} \ name"#.into(),
        services: vec![
            r#"wi"fi"#.into(),
            "a,b".into(),
            "NULL".into(),
            String::new(),
        ],
        opened: Some(jiff::civil::date(1865, 4, 26)),
        opens_at: Some(jiff::civil::time(6, 15, 30, 0)),
        photo: Some(File::new("stations/odd.jpg")),
        position: Some(Point {
            lng: -4.48,
            lat: 48.39,
        }),
        ..new_station(&brest, "ODD")
    };
    let plain = Station {
        services: Vec::new(),
        opened: None,
        photo: None,
        position: None,
        manager_id: None,
        ..new_station(&brest, "PLN")
    };
    let rows = db.bulk_create(&[odd.clone(), plain.clone()]).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (rows[0].code.as_str(), rows[1].code.as_str()),
        ("ODD", "PLN")
    );
    assert!(rows[0].id > brest.id && rows[1].id > rows[0].id);
    let stored = station(&db, "ODD").await;
    assert_eq!(stored.name, odd.name);
    assert_eq!(stored.services, odd.services);
    assert_eq!((stored.opened, stored.opens_at), (odd.opened, odd.opens_at));
    assert_eq!(
        stored.photo.map(|f| f.key().to_owned()),
        Some("stations/odd.jpg".into())
    );
    assert_eq!(stored.position, odd.position);
    let stored = station(&db, "PLN").await;
    assert_eq!((stored.services.len(), stored.position), (0, None));
    assert_eq!(db.bulk_create::<Station>(&[]).await.unwrap().len(), 0);
}

/// More rows than a batch: three statements, one transaction. The
/// behaviours stamp each row; a row breaking a unique in the last batch
/// leaves nothing written.
#[zeste::test(seed = "../seed.sql")]
async fn batches_are_all_or_nothing(t: Test) {
    let db = t.db.clone();
    let lines: Vec<Line> = (0..25_000).map(|n| line(format!("B{n}"))).collect();
    let rows = db.bulk_create(&lines).await.unwrap();
    assert_eq!(rows.len(), 25_000);
    assert_eq!(
        (rows[0].code.as_str(), rows[24_999].code.as_str()),
        ("B0", "B24999")
    );
    assert!(rows.iter().all(|r| r.created > jiff::Timestamp::UNIX_EPOCH));
    assert_eq!(rows[7].content_html, "<p><em>Line</em></p>\n");
    assert_eq!(rows[7].flags, vec!["night".to_owned()]);

    let mut again: Vec<Line> = (0..20_500).map(|n| line(format!("C{n}"))).collect();
    again.push(line("B3".into()));
    assert!(db.bulk_create(&again).await.is_err());
    assert_eq!(count::<Line>(&db).await, 25_000);
}

/// `Conflicts::ignore()`: the rows that break a unique are left out, of
/// the table and of the answer.
#[zeste::test(seed = "../seed.sql")]
async fn conflicts_ignored(t: Test) {
    let db = t.db.clone();
    let brest = station(&db, "BRE").await;
    let rows = [
        new_station(&brest, "NEW1"),
        new_station(&brest, "BRE"),
        new_station(&brest, "NEW2"),
    ];
    let made = db
        .bulk_create_with(&rows, Conflicts::ignore())
        .await
        .unwrap();
    let codes: Vec<&str> = made.iter().map(|s| s.code.as_str()).collect();
    assert_eq!(codes, ["NEW1", "NEW2"]);
    assert_eq!(station(&db, "BRE").await.name, "Brest");
    assert_eq!(count::<Station>(&db).await, 8);
}

/// `Conflicts::update(unique, &[columns])`: the row met is written, those
/// columns only; every row answered, in order.
#[zeste::test(seed = "../seed.sql")]
async fn conflicts_updated(t: Test) {
    let db = t.db.clone();
    let brest = station(&db, "BRE").await;
    let moved = Station {
        name: "Brest Gare".into(),
        city: "Not written".into(),
        ..brest.clone()
    };
    let rows = [new_station(&brest, "NEW1"), moved];
    let conflicts = Conflicts::update(StationUnique::Code, &[StationColumn::Name]);
    let made = db.bulk_create_with(&rows, conflicts).await.unwrap();
    assert_eq!(made.len(), 2);
    assert_eq!(
        (made[1].id, made[1].name.as_str()),
        (brest.id, "Brest Gare")
    );
    assert_eq!(made[1].city, "Brest");

    // Two rows of one target's values: refused before anything is sent.
    let twice = [new_station(&brest, "TWO"), new_station(&brest, "TWO")];
    let conflicts = Conflicts::update(StationUnique::Code, &[StationColumn::Name]);
    assert!(db.bulk_create_with(&twice, conflicts).await.is_err());
    assert_eq!(count::<Station>(&db).await, 7);
}

/// `bulk_update` writes the columns named, arrays and geographies
/// included, each row by its key; the others are kept.
#[zeste::test(seed = "../seed.sql")]
async fn bulk_update_writes_the_columns_named(t: Test) {
    let db = t.db.clone();
    let all = db.all(&Query::<Station>::new()).await.unwrap();
    let changed: Vec<Station> = all
        .iter()
        .map(|s| Station {
            services: vec![format!("{}-wifi", s.code), "a \"b\"".into()],
            position: Some(Point {
                lng: 2.0,
                lat: 48.0 + s.id.into_raw() as f64 / 10.0,
            }),
            name: "Not written".into(),
            ..s.clone()
        })
        .collect();
    let columns = [StationColumn::Services, StationColumn::Position];
    assert_eq!(db.bulk_update(&changed, &columns).await.unwrap(), 6);
    let brest = station(&db, "BRE").await;
    assert_eq!(brest.name, "Brest");
    assert_eq!(brest.services, ["BRE-wifi", "a \"b\""]);
    assert_eq!(
        brest.position,
        Some(Point {
            lng: 2.0,
            lat: 48.3
        })
    );

    // Two objects of one key: refused.
    let twice = [brest.clone(), brest];
    assert!(
        db.bulk_update(&twice, &[StationColumn::Name])
            .await
            .is_err()
    );
}

/// A read-only handle writes nothing.
#[zeste::test(seed = "../seed.sql")]
async fn read_only_refused(t: Test) {
    let db = t.db.read_only();
    let brest = station(&db, "BRE").await;
    assert!(db.bulk_create(&[new_station(&brest, "RO")]).await.is_err());
    assert!(
        db.bulk_update(&[brest], &[StationColumn::Name])
            .await
            .is_err()
    );
}
