//! Reading more than rows: aggregates over a relation, loaders, unions and
//! correlation, only the selected fields' columns, typed keys aggregated.

use super::*;

#[zeste::test(seed = "../../seed.sql")]
async fn aggregates_over_a_relation(t: Test) {
    let db = t.db.clone();
    // Per train: its wagons, their capacity, those for passengers.
    let wagons = || Train::wagons().rows();
    let seated = || Train::wagons().filter(|w| w.kind().ne("freight"));
    let select = Query::<Train>::new()
        .select((
            Train::id().raw(),
            wagons().count(),
            wagons().sum(|w| w.capacity()),
            seated().count(),
            seated().max(|w| w.capacity()),
        ))
        .order_by([Train::id().asc()]);
    // A sum is a `bigint`; a maximum has the type of its column, here an
    // `integer`: the rows are `(i64, i64, Option<i64>, i64, Option<i32>)`.
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(
        rows,
        vec![
            (1, 3, Some(8), 3, Some(4)),
            (2, 2, Some(1500), 0, None),
            (3, 1, Some(50), 1, Some(50)),
        ]
    );
    // The same computed for every train at once, by one grouped query
    // joined to the trains, and used as a filter.
    let wagons = || Train::wagons().rows().grouped();
    let select = Query::<Train>::new()
        .filter(wagons().count().ge(2))
        .select((
            Train::id().raw(),
            wagons().count(),
            wagons().sum(|w| w.capacity()),
        ))
        .order_by([wagons().sum(|w| w.capacity()).desc()]);
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(rows, vec![(2, 2, Some(1500)), (1, 3, Some(8))]);
    // The aggregates' shortcuts on the relation itself, as `count()`.
    let select = Query::<Train>::new()
        .select((
            Train::id().raw(),
            Train::wagons().sum(|w| w.capacity()),
            Train::wagons().min(|w| w.position()),
            Train::wagons().max(|w| w.capacity()),
        ))
        .order_by([Train::id().asc()]);
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(rows[1], (2, Some(1500), Some(1), Some(1000)));
    // Seven columns and more: a tuple, up to twelve.
    let select = Query::<Train>::new()
        .filter(Train::id().eq(TrainId::new(2)))
        .select((
            Train::id().raw(),
            Train::id().raw(),
            Train::id().raw(),
            Train::id().raw(),
            Train::id().raw(),
            Train::id().raw(),
            Train::wagons().count(),
        ));
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(rows, [(2, 2, 2, 2, 2, 2, 2)]);

    // A grouped query of its own: reservations per journey, for the
    // journeys with at least two. Its count is the number of its groups.
    let per_journey = Query::<Reservation>::new()
        .filter(Reservation::status().eq(ReservationStatus::Booked))
        .group_by(Reservation::journey_id())
        .having(func::count().ge(2))
        .select((Reservation::journey_id().raw(), func::count()));
    assert_eq!(db.count(&per_journey).await.unwrap(), 1);
    let rows = db.rows(&per_journey).await.unwrap();
    assert_eq!(rows, vec![(1, 3)]);

    // An aggregate through a link table: the groups of each user.
    let groups = || User::groups().rows().grouped();
    let select = Query::<User>::new()
        .select((User::username(), groups().count()))
        .order_by([User::id().asc()]);
    let rows = db.rows(&select).await.unwrap();
    let counts: Vec<i64> = rows.iter().map(|row| row.1).collect();
    assert_eq!(counts, vec![0, 0, 1, 2, 0]);
}

#[zeste::test(seed = "../../seed.sql")]
async fn loaders_read_a_page_in_one_query(t: Test) {
    let db = t.db.clone();
    // The wagons of a page of trains; 99 does not exist.
    let by_train = db
        .load_many(
            Query::<Wagon>::new().order_by([Wagon::position().asc()]),
            Wagon::train_id(),
            [1, 2, 99, 2].map(Id::new),
        )
        .await
        .unwrap();
    assert_eq!(
        grouped(&by_train, |w| w.id),
        vec![(1, vec![1, 2, 3]), (2, vec![4, 5])]
    );
    // The filters of the base query are kept.
    let freight = db
        .load_many(
            Query::<Wagon>::new().filter(Wagon::kind().eq("freight")),
            Wagon::train_id(),
            [1, 2].map(Id::new),
        )
        .await
        .unwrap();
    assert_eq!(grouped(&freight, |w| w.id), vec![(2, vec![4, 5])]);

    // Through a link table.
    let by_user = db
        .load_m2m(
            Query::<Group>::new().order_by([Group::id().asc()]),
            &USER_GROUPS,
            [3, 4, 5].map(Id::new),
        )
        .await
        .unwrap();
    assert_eq!(
        grouped(&by_user, |g| g.id),
        vec![(3, vec![2]), (4, vec![1, 2])]
    );
    // The targets of a page's foreign keys.
    let journeys = db.all(&Query::<Journey>::new()).await.unwrap();
    let trains = db
        .load_one(Query::<Train>::new(), journeys.iter().map(|j| j.train_id))
        .await
        .unwrap();
    assert_eq!(trains.len(), 3);
    assert_eq!(trains[&Id::new(2)].name, "Armor Fret");

    // No database at all: an empty key list does not execute anything.
    let nowhere = Db::connect("postgres://nobody@127.0.0.1:1/none").unwrap();
    let none = nowhere
        .load_many(
            Query::<Wagon>::new(),
            Wagon::train_id(),
            Vec::<TrainId>::new(),
        )
        .await
        .unwrap();
    assert!(none.is_empty());
    // A link that leads to another model does not compile (see
    // `zeste::model_checks`): `USER_GROUPS` is a `Link<User, Group>`.
    let none = nowhere
        .load_m2m(Query::<Group>::new(), &USER_GROUPS, Vec::<i64>::new())
        .await
        .unwrap();
    assert!(none.is_empty());
}

#[zeste::test(seed = "../../seed.sql")]
async fn unions_and_correlation(t: Test) {
    let db = t.db.clone();
    // The stations a journey leaves from and those one stops at, each with
    // a score: a station both have comes twice, once per score.
    const SCORE: Extra<i64> = Extra::new("score");
    let score = || SCORE.value();
    let union = || {
        SCORE.union([
            (
                Query::<Station>::new().filter(Station::departures().count().ge(1)),
                func::int(10),
            ),
            (
                Query::<Station>::new().filter(
                    Query::<Stop>::new()
                        .filter(Stop::station_id().eq(Station::id().outer()))
                        .exists(),
                ),
                func::int(0),
            ),
        ])
    };
    let listed = |q: Query<Station>| {
        q.order_by([score().desc(), Station::id().asc()])
            .select((Station::id().raw(), score()))
    };
    let rows = db.rows(&listed(union())).await.unwrap();
    assert_eq!(rows, vec![(1, 10), (2, 10), (3, 10), (1, 0), (2, 0)]);
    assert_eq!(db.count(&union()).await.unwrap(), 5);
    // Filtered through a relation like any query.
    let breton = union().filter(Station::region().name().eq("Bretagne"));
    let rows = db.rows(&listed(breton)).await.unwrap();
    assert_eq!(rows, vec![(2, 10), (2, 0)]);

    // `.outer()` two queries down: the regions with a station a journey
    // arrives at with more platforms than the region's own id.
    let arriving = Query::<Journey>::new()
        .filter(Journey::destination_id().eq(Station::id().outer()))
        .filter(Station::platforms().outer().ge(Region::id().raw().outer()));
    let with_arrivals = Query::<Station>::new()
        .filter(Station::region_id().eq(Region::id().outer()))
        .filter(arriving.exists());
    let regions = Query::<Region>::new()
        .filter(with_arrivals.exists())
        .select(Region::id().raw())
        .order_by([Region::id().asc()]);
    let rows = db.rows(&regions).await.unwrap();
    assert_eq!(rows, vec![(1,), (3,), (4,), (5,)]);
}

/// A list reads the columns its fields need, not the whole row.
#[zeste::test(seed = "../../seed.sql")]
async fn only_the_columns_of_the_selected_fields_are_read(t: Test) {
    use sample::api::network::stations::StationOut;
    use zeste::api::{FieldSet, QueryParams, Serializer, UnknownFields};

    let db = t.db.clone();
    let fields = |query: &str| {
        let params = QueryParams::parse(query);
        FieldSet::from_params(
            StationOut::FIELDS,
            StationOut::ALIASES,
            &params,
            UnknownFields::Reject,
            None,
        )
        .unwrap()
    };
    // The key is always read, and what the mandatory fields need; a nested
    // or computed field reads its key.
    assert_eq!(
        StationOut::columns(&fields("fields=city")),
        Some(vec!["id", "code", "name", "city", "status"])
    );
    let nested = StationOut::columns(&fields("fields=region_path")).unwrap();
    assert!(nested.contains(&"region_id"), "{nested:?}");

    let query = Query::<Station>::new().order_by([Station::id().asc()]);
    insta::assert_snapshot!(
        "only_columns",
        query.only(&["id", "name"]).to_sql().unwrap().to_string()
    );
    // What was not read has its type's default value.
    let mut rows = db
        .all_partial(&query, (Station::id(), Station::name()))
        .await
        .unwrap();
    assert_eq!(rows.len(), 6);
    // A partial model reads as its model.
    assert_eq!(
        (rows[0].id, rows[0].name.as_str()),
        (Id::new(1), "Paris Montparnasse")
    );
    assert_eq!(rows[0].code, "");
    assert_eq!(rows[0].present(), ["id", "name"]);
    // The key is read even when it is not asked for.
    let named = db.all_partial(&query, Station::name()).await.unwrap();
    assert_eq!(named[0].present(), ["id", "name"]);
    assert_eq!(named[0].id, 1);

    // A column of another table, or a value computed, is refused.
    let far = db
        .all_partial(&query, (Station::id(), Station::region().name()))
        .await
        .unwrap_err();
    assert!(
        far.to_string()
            .contains("`region__name` is another table's"),
        "{far}"
    );
    let computed = db.all_partial(&query, func::int(1)).await;
    assert!(computed.is_err());

    // Written by the columns it read: the others are as they were.
    let code = db.first(&query).await.unwrap().unwrap().code;
    let station = &mut rows[0];
    let refused = station
        .update(&db, &[StationColumn::Code])
        .await
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("`code` was not read by this partial"),
        "{refused}"
    );
    station.change(|s| s.name = "Paris Montparnasse 1".to_owned());
    station.update(&db, &[StationColumn::Name]).await.unwrap();
    let written = db.first(&query).await.unwrap().unwrap();
    assert_eq!(
        (written.name.as_str(), &written.code),
        ("Paris Montparnasse 1", &code)
    );
    // After an update the row was read whole.
    assert_eq!(station.code, code);

    // Or read whole: the model itself, which can be saved.
    let mut whole: Station = rows.remove(1).complete(&db).await.unwrap();
    assert_ne!(whole.code, "");
    whole.save(&db).await.unwrap();
}

/// `array_agg` on a column of typed keys reads them as such.
#[zeste::test(seed = "../../seed.sql")]
async fn array_agg_of_typed_keys(t: Test) {
    let db = t.db.clone();
    let select = Query::<Wagon>::new()
        .group_by(Wagon::train_id())
        .select((Wagon::train_id(), Wagon::id().array_agg()))
        .order_by([Wagon::train_id().asc()]);
    let rows = db.rows(&select).await.unwrap();
    let all: Vec<sample::fleet::WagonId> = db
        .rows(&Query::<Wagon>::new().select(Wagon::id()))
        .await
        .unwrap()
        .into_iter()
        .map(|(id,)| id)
        .collect();
    assert_eq!(
        rows.iter().map(|(_, ids)| ids.len()).sum::<usize>(),
        all.len()
    );
    assert!(rows.iter().all(|(_, ids)| ids.is_sorted()));
}

/// A check over every reservation, read in chunks: the booked seats
/// beyond their wagon's capacity. The seed has none; one is made.
#[zeste::test(seed = "../../seed.sql")]
async fn a_check_read_in_chunks(t: Test) {
    let db = t.db.clone();
    let check = || sample::ops::booking::seats_beyond_capacity(&db, 2);
    assert!(check().await.unwrap().is_empty());
    // Reservation 2 is in wagon 1, of 4 seats: its seat 2 becomes 9.
    let second = sample::seed::reservation(2);
    db.execute(
        &Update::<Reservation>::new()
            .set(Reservation::seat(), Some(9))
            .filter(Reservation::id().eq(second)),
    )
    .await
    .unwrap();
    assert_eq!(check().await.unwrap(), [second]);
}

/// `zeste::db::record`: every statement run in the task, by any `Db`,
/// recorded; an inner scope tells the outer one.
#[zeste::test(seed = "../../seed.sql")]
async fn statements_recorded_in_a_scope(t: Test) {
    let db = t.db.clone();
    let ((trains, inner), outer) = zeste::db::record(async {
        let trains = db.all(&Query::<Train>::new()).await.unwrap().len();
        let (_, inner) =
            zeste::db::record(async { db.clone().all(&Query::<Station>::new()).await.unwrap() })
                .await;
        // What a kept piece read, told again.
        zeste::db::Recording::read_in_scope(&["network_region".to_owned()]);
        (trains, inner)
    })
    .await;
    assert!(trains > 0);
    assert_eq!(inner.tables(), ["network_station"]);
    let mut tables = outer.tables();
    tables.sort();
    assert_eq!(tables, ["fleet_train", "network_region", "network_station"]);
    // Outside a scope: nothing recorded, nothing fails.
    db.all(&Query::<Train>::new()).await.unwrap();
    assert_eq!(outer.statements().len(), 3);
}
