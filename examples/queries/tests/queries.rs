//! Every query of the example, on PostgreSQL: each test in a transaction
//! rolled back, on `seed.sql`.

use queries::models::{
    Access, Article, ArticleGrant, ArticleId, Facilities, Journey, JourneyColumn, JourneyId,
    RecordStatus, RegionId, Reservation, Station, StationId, TrainId, WagonId,
};
use queries::{combining, computing, finding, reading, rows, searching, statements, writing};
use zeste::api::Identity;
use zeste::db::Error;
use zeste::db::types::Vector;
use zeste::prelude::*;
use zeste::testing::Test;
use zeste_auth::models::GroupId;

#[test]
fn the_application_holds_together() {
    zeste::testing::check(&queries::app());
}

#[test]
fn the_migrations_build_what_the_models_describe() {
    zeste::testing::check_database(&queries::app());
}

/// The names of what a query found.
fn names(stations: &[Station]) -> Vec<&str> {
    stations.iter().map(|s| s.name.as_str()).collect()
}

#[zeste::test(app = queries::app(), seed = "../seed.sql")]
async fn conditions_and_aggregates(t: Test) -> Result<(), Error> {
    let found = finding::of_region(&t.db, "Bretagne").await?;
    assert_eq!(names(&found), ["Brest", "Rennes"]);
    assert!(found[0].facilities.wifi);
    assert_eq!(found[0].status, RecordStatus::Ok);
    let idle = finding::without_departure(&t.db).await?;
    assert_eq!(idle.len(), 2);
    let regions = finding::by_region(&t.db).await?;
    let bretagne = ("Bretagne".to_owned(), 3, Some(18));
    assert_eq!(regions, [bretagne, ("Normandie".to_owned(), 1, Some(3))]);
    assert_eq!(finding::seats(&t.db, "J100").await?, Some(100));
    assert_eq!(finding::within(&t.db, "France").await?.len(), 2);
    Ok(())
}

#[zeste::test(app = queries::app(), seed = "../seed.sql")]
async fn rows_cases_and_windows(t: Test) -> Result<(), Error> {
    let sheets = rows::sheets(&t.db).await?;
    assert_eq!(
        (sheets[0].region.as_str(), sheets[0].departures),
        ("Bretagne", 2)
    );
    assert_eq!(sheets[2].share, 0.0);
    let seats = computing::seats(&t.db).await?;
    let seats: Vec<i32> = seats
        .into_iter()
        .map(|(_, seats): (WagonId, _)| seats)
        .collect();
    assert_eq!(seats, [60, 20, 0]);
    let ranked = computing::ranked(&t.db).await?;
    assert_eq!(ranked[1], ("Rennes".to_owned(), 1, Some(10)));
    assert_eq!(ranked[2], ("Rennes Pontchaillou".to_owned(), 2, Some(12)));
    Ok(())
}

#[zeste::test(app = queries::app(), seed = "../seed.sql")]
async fn unions_and_a_tree(t: Test) -> Result<(), Error> {
    assert_eq!(combining::names(&t.db).await?.len(), 8);
    let scored = combining::scored(&t.db, "Rennes").await?;
    assert_eq!(scored, [(StationId::new(2), 2), (StationId::new(3), 1)]);
    let mut tree = combining::tree(&t.db, RegionId::new(1)).await?;
    tree.sort_by_key(|below| (below.depth, below.id));
    let last = tree.last().map(|below| (below.name.as_str(), below.depth));
    assert_eq!((tree.len(), last), (4, Some(("Finistère", 2))));
    Ok(())
}

#[zeste::test(app = queries::app(), seed = "../seed.sql")]
async fn searches(t: Test) -> Result<(), Error> {
    let found = searching::named(&t.db, "la gare de rennes").await?;
    assert_eq!(found.map(|article| article.id), Some(ArticleId::new(3)));
    let found = searching::words(&t.db, "train de nuit -bus").await?;
    assert_eq!(found.len(), 1);

    // A member of the group of `seed.sql`.
    let alice = Identity {
        id: 1.into(),
        group_ids: vec![1].into(),
        ..Default::default()
    };
    let near = || Vector(vec![1.0, 0.0, 0.0]);
    assert!(searching::nearest(&t.db, &alice, near()).await?.is_empty());
    let grant = Insert::<ArticleGrant>::new()
        .value(ArticleGrant::target_id(), ArticleId::new(1))
        .value(ArticleGrant::group_id(), Some(GroupId::new(1)))
        .value(ArticleGrant::permission(), Access::Translate);
    t.db.insert(&grant).await?;
    let pieces = searching::nearest(&t.db, &alice, near()).await?;
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].text, "Un train de nuit");
    let edit = Article::granted(&alice, Access::Edit);
    assert_eq!(t.db.count(&Query::<Article>::new().filter(edit)).await?, 0);
    Ok(())
}

#[zeste::test(app = queries::app(), seed = "../seed.sql")]
async fn reading_and_writing(t: Test) -> Result<(), Box<dyn std::error::Error>> {
    let station = reading::renamed(&t.db, StationId::new(1), "Brest-Ville").await?;
    let mut station = station.ok_or("no station 1")?;
    assert_eq!(
        (station.name.as_str(), station.platforms),
        ("Brest-Ville", 6)
    );

    station.name = "Brest".to_owned();
    let (station, created) = writing::put(&t.db, &station).await?;
    assert_eq!((station.name.as_str(), created), ("Brest", false));
    let quimper = Station {
        id: StationId::new(0),
        code: "QUI".to_owned(),
        name: "Quimper".to_owned(),
        city: "Quimper".to_owned(),
        platforms: 5,
        region_id: RegionId::new(3),
        status: RecordStatus::Ko,
        facilities: Json(Facilities::default()),
    };
    assert_eq!(writing::load(&t.db, &[station, quimper]).await?.len(), 2);
    assert_eq!(writing::extend(&t.db, "Rennes").await?, 2);

    let mut out = Vec::new();
    reading::passengers(&t.db, &mut out).await?;
    assert_eq!(String::from_utf8(out)?.lines().count(), 3);
    Ok(())
}

/// The hook of the journeys, then what reads its mark; the statement.
#[zeste::test(app = queries::app(), seed = "../seed.sql")]
async fn a_journey_changes_trains(t: Test) -> Result<(), Error> {
    let journey = Query::<Journey>::new().filter(Journey::id().eq(JourneyId::new(1)));
    let mut journey = t.db.all(&journey).await?.remove(0);
    assert_eq!(statements::booked(&t.db, 1).await?.len(), 2);
    journey.train_id = TrainId::new(2);
    journey.update(&t.db, &[JourneyColumn::TrainId]).await?;
    let moved = statements::booked(&t.db, 2).await?;
    assert_eq!(moved, [("Brest".to_owned(), 2)]);
    assert_eq!(reading::homonyms(&t.db, "no such name").await?, Some(0));
    for (reservation, length) in reading::name_lengths(&t.db).await? {
        assert_eq!(reservation.passenger.chars().count() as i32, length);
    }
    assert_eq!(reading::reseat(&t.db).await?, 2);
    let left = Query::<Reservation>::new().filter(Reservation::to_reseat().eq(true));
    assert_eq!(t.db.count(&left).await?, 0);
    Ok(())
}
