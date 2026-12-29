//! An object written by itself: insert, save, update, their raw variants,
//! refresh, delete and delete_cascade; the model's behaviours on them.

mod common;

use zeste::testing::Test;

use network_models::{Image, ImageId, Line, LineColumn, LineId, Station, StationColumn, StationId};
use timetable_models::{Journey, JourneyId};
use zeste::prelude::*;

async fn station(db: &Db, id: StationId) -> Station {
    db.first(&Query::<Station>::new().filter(Station::id().eq(id)))
        .await
        .unwrap()
        .unwrap()
}

#[zeste::test(seed = "../seed.sql")]
async fn insert_save_update(t: Test) {
    let db = t.db.clone();
    // A copy of Brest, inserted: a new id, the rest as given.
    let mut copy = station(&db, Id::new(3)).await;
    copy.code = "BRE2".into();
    let mut copy = copy.insert(&db).await.unwrap();
    assert!(copy.id > 6);
    assert_eq!((copy.name.as_str(), copy.platforms), ("Brest", 6));

    // Saved: every column.
    copy.name = "Brest Saint-Marc".into();
    copy.platforms = 2;
    copy.save(&db).await.unwrap();
    let read = station(&db, copy.id).await;
    assert_eq!(
        (read.name.as_str(), read.platforms),
        ("Brest Saint-Marc", 2)
    );

    // Updated: only the columns named; the others stay as the database has them.
    copy.name = "Not this one".into();
    copy.city = "Plouzané".into();
    copy.update(&db, &[StationColumn::City]).await.unwrap();
    assert_eq!(
        (copy.name.as_str(), copy.city.as_str()),
        ("Brest Saint-Marc", "Plouzané"),
        "read again"
    );
    assert_eq!(StationColumn::City.name(), "city");

    // A row that is not there: NotFound.
    let mut gone = copy.clone();
    assert_eq!(gone.delete(&db).await.unwrap(), 1);
    assert!(matches!(
        gone.save(&db).await,
        Err(zeste::db::Error::NotFound(_))
    ));
    assert!(matches!(
        gone.refresh(&db).await,
        Err(zeste::db::Error::NotFound(_))
    ));
    assert_eq!(gone.delete(&db).await.unwrap(), 0);
}

#[zeste::test(seed = "../seed.sql")]
async fn the_models_behaviours(t: Test) {
    let db = t.db.clone();
    let template = Line {
        id: Id::new(0),
        code: "L1".into(),
        name: "Atlantique".into(),
        logo_id: None,
        created: jiff::Timestamp::UNIX_EPOCH,
        updated: jiff::Timestamp::UNIX_EPOCH,
        flags: Vec::new(),
        content_src: "*Brest*".into(),
        content_html: String::new(),
    };
    // Behaviours run: the times are now, the HTML is rendered.
    let mut line = template.insert(&db).await.unwrap();
    assert!(line.created > jiff::Timestamp::UNIX_EPOCH);
    assert_eq!(line.created, line.updated);
    assert_eq!(line.content_html.trim(), "<p><em>Brest</em></p>");
    // Raw: as given.
    let raw = Line {
        code: "L2".into(),
        ..template.clone()
    }
    .insert_raw(&db)
    .await
    .unwrap();
    assert_eq!(
        (raw.created, raw.content_html.as_str()),
        (jiff::Timestamp::UNIX_EPOCH, "")
    );

    // A save moves `updated` and renders again; a raw save does neither.
    let created = line.created;
    line.content_src = "**Quimper**".into();
    line.save(&db).await.unwrap();
    assert!(line.updated > created && line.created == created);
    assert_eq!(line.content_html.trim(), "<p><strong>Quimper</strong></p>");
    let updated = line.updated;
    line.content_src = "plain".into();
    line.save_raw(&db).await.unwrap();
    line.refresh(&db).await.unwrap();
    assert_eq!(
        (line.updated, line.content_html.trim()),
        (updated, "<p><strong>Quimper</strong></p>")
    );

    // An update of the source: its HTML and `updated` with it.
    line.content_src = "_Morlaix_".into();
    line.update(&db, &[LineColumn::ContentSrc]).await.unwrap();
    assert!(line.updated > updated);
    assert_eq!(line.content_html.trim(), "<p><em>Morlaix</em></p>");
}

#[zeste::test(seed = "../seed.sql")]
async fn deleting(t: Test) {
    let db = t.db.clone();
    // Paris: journeys leave from it (`restrict`): refused by the database.
    let paris = station(&db, Id::new(1)).await;
    let refused = paris.delete(&db).await.unwrap_err();
    assert!(refused.constraint().is_some(), "{refused}");
    // A journey, with what depends on it: its stops, its reservations.
    let journey = db
        .first(&Query::<Journey>::new().filter(Journey::id().eq(JourneyId::new(1))))
        .await
        .unwrap()
        .unwrap();
    let schema = sample::app().schema();
    let deleted = journey.delete_cascade(&db, &schema).await.unwrap();
    assert!(deleted.count >= 3, "{deleted:?}");
    let tables: Vec<&str> = deleted.details.iter().map(|(t, _)| *t).collect();
    assert!(
        tables.contains(&"timetable_stop") && tables.contains(&"booking_reservation"),
        "{tables:?}"
    );
    assert!(
        db.first(&Query::<Journey>::new().filter(Journey::id().eq(JourneyId::new(1))))
            .await
            .unwrap()
            .is_none()
    );
}

/// The arrival times of a journey's stops, in order.
async fn stop_times(db: &Db, journey: JourneyId) -> Vec<Option<jiff::Timestamp>> {
    db.all(
        &Query::<timetable_models::Stop>::new()
            .filter(timetable_models::Stop::journey_id().eq(journey))
            .order_by([timetable_models::Stop::rank().asc()]),
    )
    .await
    .unwrap()
    .into_iter()
    .map(|stop| stop.arrives_at)
    .collect()
}

#[zeste::test(seed = "../seed.sql")]
async fn the_models_hooks(t: Test) {
    use timetable_models::JourneyColumn;
    let db = t.db.clone();
    let shifted = |times: &[Option<jiff::Timestamp>], minutes: i64| -> Vec<_> {
        times
            .iter()
            .map(|t| t.map(|t| t + jiff::SignedDuration::from_mins(minutes)))
            .collect()
    };
    let mut journey = db
        .first(&Query::<Journey>::new().filter(Journey::id().eq(JourneyId::new(1))))
        .await
        .unwrap()
        .unwrap();
    let before = stop_times(&db, Id::new(1)).await;
    assert!(
        before.iter().any(Option::is_some),
        "the seed has stop times"
    );

    // `save`: the hook (MoveStops) sees the departure move, the stops follow.
    journey.departs_at += jiff::SignedDuration::from_mins(30);
    journey.arrives_at += jiff::SignedDuration::from_mins(30);
    journey.save(&db).await.unwrap();
    assert_eq!(stop_times(&db, Id::new(1)).await, shifted(&before, 30));

    // `update` of another column: the departure did not move, nor the stops.
    journey.status = "running".into();
    journey.update(&db, &[JourneyColumn::Status]).await.unwrap();
    assert_eq!(stop_times(&db, Id::new(1)).await, shifted(&before, 30));

    // The raw variants run no hook.
    journey.departs_at += jiff::SignedDuration::from_mins(5);
    journey.save_raw(&db).await.unwrap();
    assert_eq!(stop_times(&db, Id::new(1)).await, shifted(&before, 30));

    // Nor does a query: it is about rows, not a journey.
    db.execute(
        &Update::<Journey>::new()
            .set(
                Journey::departs_at(),
                journey.departs_at + jiff::SignedDuration::from_mins(5),
            )
            .filter(Journey::id().eq(JourneyId::new(1))),
    )
    .await
    .unwrap();
    assert_eq!(stop_times(&db, Id::new(1)).await, shifted(&before, 30));

    // In a transaction of the caller's, the hook's write goes with the
    // journey's: rolled back, neither is kept.
    journey.refresh(&db).await.unwrap();
    let tx = db.begin().await.unwrap();
    let mut inside = journey.clone();
    inside.departs_at += jiff::SignedDuration::from_mins(60);
    inside.save(tx.db()).await.unwrap();
    assert_eq!(stop_times(tx.db(), Id::new(1)).await, shifted(&before, 90));
    tx.rollback().await.unwrap();
    assert_eq!(stop_times(&db, Id::new(1)).await, shifted(&before, 30));
}

/// An m2m relation's links, added and removed (Django's `.add()`,
/// `.remove()`), and their ids as DRF sends them.
#[zeste::test(seed = "../seed.sql")]
async fn links_of_an_m2m(t: Test) {
    use network_models::LINE_IMAGES;
    let db = t.db.clone();
    let images: Vec<(ImageId,)> = db
        .query_sql(
            "INSERT INTO network_image (file, title) \
             VALUES ('a.png', 'a'), ('b.png', 'b') RETURNING id",
            &[],
        )
        .await
        .unwrap();
    let (a, b) = (images[0].0, images[1].0);
    let line = |code: &str| Line {
        id: Id::new(0),
        code: code.into(),
        name: code.into(),
        logo_id: None,
        created: jiff::Timestamp::now(),
        updated: jiff::Timestamp::now(),
        flags: Vec::new(),
        content_src: String::new(),
        content_html: String::new(),
    };
    let (one, two) = (
        line("L1").insert(&db).await.unwrap().id,
        line("L2").insert(&db).await.unwrap().id,
    );
    // Linked once, whatever the number of times asked.
    assert!(db.link(&LINE_IMAGES, one, b).await.unwrap());
    assert!(db.link(&LINE_IMAGES, one, a).await.unwrap());
    assert!(!db.link(&LINE_IMAGES, one, a).await.unwrap());
    // By the related key, or in the links' order.
    let by_key = db
        .load_m2m_ids(&LINE_IMAGES, [one, two], false)
        .await
        .unwrap();
    let in_order = db
        .load_m2m_ids(&LINE_IMAGES, [one, two], true)
        .await
        .unwrap();
    let mine = |m: &std::collections::HashMap<LineId, Vec<ImageId>>| {
        m[&one]
            .iter()
            .copied()
            .filter(|i| *i == a || *i == b)
            .collect::<Vec<_>>()
    };
    assert_eq!(mine(&by_key), vec![a, b]);
    assert_eq!(mine(&in_order), vec![b, a]);
    assert!(by_key.contains_key(&two), "every key has its list");
    // Through a query on the images: in its order, only those it keeps.
    let by_title = db
        .load_m2m_ids_in(
            Query::<Image>::new().order_by([Image::title().desc()]),
            &LINE_IMAGES,
            [one, two],
        )
        .await
        .unwrap();
    assert_eq!(mine(&by_title), vec![b, a]);
    assert_eq!(
        by_title[&two],
        Vec::<ImageId>::new(),
        "every key has its list"
    );
    let only_a = db
        .load_m2m_ids_in(
            Query::<Image>::new().filter(Image::title().eq("a")),
            &LINE_IMAGES,
            [one],
        )
        .await
        .unwrap();
    assert_eq!(mine(&only_a), vec![a]);
    // Removed.
    assert!(db.unlink(&LINE_IMAGES, one, b).await.unwrap());
    assert!(!db.unlink(&LINE_IMAGES, one, b).await.unwrap());
    assert_eq!(
        mine(&db.load_m2m_ids(&LINE_IMAGES, [one], true).await.unwrap()),
        vec![a]
    );
}
