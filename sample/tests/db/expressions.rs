//! Expressions on PostgreSQL: a grouping key that holds a parameter, the
//! parts of dates, functions of several columns, conditional values,
//! aggregates with a filter.

use super::*;

/// A key of `GROUP BY` that holds a parameter is the same expression as
/// the one selected: written by its position (`GROUP BY 1`), its parameter
/// is sent once. Written again, it would be `$2` against `$1`, and
/// PostgreSQL would refuse the query (the column "must appear in the
/// GROUP BY clause").
#[zeste::test(seed = "../../seed.sql")]
async fn a_grouping_key_with_a_parameter(t: Test) {
    let db = t.db.clone();
    // The platforms, by tens: a column and a parameter.
    let tens = || Station::platforms() / 10;
    let select = Query::<Station>::new()
        .group_by(tens())
        .select((tens(), func::count()))
        .order_by([tens().asc()]);
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(rows, vec![(0, 2), (1, 2), (2, 2)]);
}

/// The parts of a moment at UTC and in Paris, around midnight: J200
/// leaves on 1 May 2030 at 22:00 UTC, midnight of the 2nd in Paris.
#[zeste::test(seed = "../../seed.sql")]
async fn the_parts_of_a_moment(t: Test) {
    use zeste::query::jiff;
    let db = t.db.clone();
    let at = || Journey::departs_at();
    let paris = || at().in_zone(jiff::tz::get!("Europe/Paris"));
    let j200 = || Query::<Journey>::new().filter(Journey::code().eq("J200"));
    let clock = j200().select((
        at().year(),
        at().month(),
        at().day(),
        at().hour(),
        paris().day(),
        paris().hour(),
        paris().minute(),
        paris().second(),
    ));
    let rows = db.rows(&clock).await.unwrap();
    assert_eq!(rows, vec![(2030, 5, 1, 22, 2, 0, 0, 0)]);
    let calendar = j200().select((
        at().week_day(),
        at().iso_week_day(),
        paris().week_day(),
        paris().iso_week_day(),
        at().quarter(),
        at().week(),
        at().iso_year(),
        at().date(),
        paris().date(),
    ));
    let rows = db.rows(&calendar).await.unwrap();
    let day = |text: &str| text.parse::<jiff::civil::Date>().unwrap();
    assert_eq!(
        rows,
        vec![(
            4,
            3,
            5,
            4,
            2,
            18,
            2030,
            day("2030-05-01"),
            day("2030-05-02")
        )]
    );

    // Django's `departs_at__year=2030, departs_at__month__gte=5`, and
    // the night trains of Paris.
    let may = Query::<Journey>::new()
        .filter(at().year().eq(2030) & at().month().ge(5))
        .select(Journey::code())
        .order_by([Journey::code().asc()]);
    let codes: Vec<String> = db
        .rows(&may)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.0)
        .collect();
    assert_eq!(codes, ["J100", "J200", "J400"]);
    let night = Query::<Journey>::new()
        .filter(paris().hour().lt(6))
        .select(Journey::code());
    assert_eq!(db.rows(&night).await.unwrap(), [("J200".to_owned(),)]);
}

/// Truncations keep the type, and group: the journeys of each month, of
/// each day in Paris; a date truncated stays a date.
#[zeste::test(seed = "../../seed.sql")]
async fn truncations_group(t: Test) {
    use zeste::query::{Unit, jiff};
    let db = t.db.clone();
    let month = || Journey::departs_at().trunc(Unit::Month);
    let per_month = Query::<Journey>::new()
        .group_by(month())
        .select((month(), func::count()))
        .order_by([month().asc()]);
    let rows = db.rows(&per_month).await.unwrap();
    let firsts: Vec<(String, i64)> = rows.iter().map(|(m, n)| (m.to_string(), *n)).collect();
    assert_eq!(
        firsts,
        [
            ("2030-04-01T00:00:00Z".to_owned(), 1),
            ("2030-05-01T00:00:00Z".to_owned(), 3)
        ]
    );

    let day = || {
        Journey::departs_at()
            .in_zone(jiff::tz::get!("Europe/Paris"))
            .trunc(Unit::Day)
    };
    let per_day = Query::<Journey>::new()
        .group_by(day())
        .select((day(), func::count()))
        .order_by([day().asc()]);
    let rows = db.rows(&per_day).await.unwrap();
    let days: Vec<(String, i64)> = rows.iter().map(|(d, n)| (d.to_string(), *n)).collect();
    assert_eq!(
        days,
        [
            ("2030-04-01T00:00:00".to_owned(), 1),
            ("2030-05-01T00:00:00".to_owned(), 1),
            ("2030-05-02T00:00:00".to_owned(), 2)
        ]
    );

    // A date: its year, its first day of the year, a unit under a day.
    let opened = Query::<Station>::new()
        .filter(Station::code().eq("PAR"))
        .select((
            Station::opened().year(),
            Station::opened().trunc(Unit::Year),
            Station::opened().trunc(Unit::Hour),
            Station::opened().week_day(),
        ));
    let rows = db.rows(&opened).await.unwrap();
    let date = |text: &str| text.parse::<jiff::civil::Date>().ok();
    assert_eq!(
        rows,
        [(Some(1840), date("1840-01-01"), date("1840-09-10"), Some(5))]
    );
}

/// Functions of several values, of texts and of numbers.
#[zeste::test(seed = "../../seed.sql")]
async fn functions_of_several_values(t: Test) {
    let db = t.db.clone();
    let rennes = || Query::<Station>::new().filter(Station::code().eq("REN"));
    let select = rennes().select((
        func::concat((Station::code(), " – ", Station::name())),
        func::concat((Station::city(), "/", Station::platforms().cast::<String>())),
        func::greatest((Station::platforms(), 20)),
        func::least((Station::platforms(), 20, 30)),
        func::null_if(Station::city(), "Rennes"),
        func::coalesce((
            func::null_if(Station::city(), "Rennes"),
            Station::name().lower(),
        )),
        func::coalesce((Station::opened(), func::now().date())),
    ));
    let rows = db.rows(&select).await.unwrap();
    let opened: jiff::civil::Date = "1857-04-26".parse().unwrap();
    assert_eq!(
        rows,
        [(
            "REN – Rennes".to_owned(),
            "Rennes/10".to_owned(),
            20,
            10,
            None,
            "rennes".to_owned(),
            opened
        )]
    );

    let texts = rennes().select((
        Station::name().upper().length(),
        Station::name().substr(2, 3),
        Station::name().replace("n", "N"),
        Station::name().left(2),
        Station::name().right(2),
        func::concat(("  ", Station::code(), "  ")).trim(),
    ));
    let rows = db.rows(&texts).await.unwrap();
    assert_eq!(
        rows,
        [(
            6,
            "enn".to_owned(),
            "ReNNes".to_owned(),
            "Re".to_owned(),
            "es".to_owned(),
            "REN".to_owned()
        )]
    );

    let numbers = rennes().select((
        (-Station::platforms()).abs(),
        (Station::platforms().cast::<f64>() / 3.0).round(),
        (Station::platforms().cast::<f64>() / 3.0).ceil(),
        (Station::platforms().cast::<f64>() / 3.0).floor(),
        Station::platforms().round(),
        (Station::platforms().cast::<f32>() / 4.0).round(),
    ));
    let rows = db.rows(&numbers).await.unwrap();
    assert_eq!(rows, [(10, 3.0, 4.0, 3.0, 10, 2.0f32)]);

    // A journey's time: `now()` is a moment.
    let to_come = Query::<Journey>::new().filter(Journey::departs_at().gt(func::now()));
    assert_eq!(db.count(&to_come).await.unwrap(), 4);
}

/// Seats per wagon: a sleeper's berths are two to a seat, freight none.
fn seats() -> Typed<i32> {
    func::case()
        .when(Wagon::kind().eq("seats"), Wagon::capacity())
        .when(Wagon::kind().eq("sleeper"), Wagon::capacity() / 2)
        .default(0)
}

/// A `case` selected, ordered by, grouped by, summed, and written.
#[zeste::test(seed = "../../seed.sql")]
async fn conditional_values(t: Test) {
    let db = t.db.clone();
    let select = Query::<Wagon>::new()
        .select((Wagon::id().raw(), seats()))
        .order_by([seats().desc(), Wagon::id().asc()]);
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(rows, [(6, 50), (1, 4), (2, 2), (3, 1), (4, 0), (5, 0)]);

    // Values only, of a type said; no default: null.
    let label = || {
        func::case::<String>()
            .when(Wagon::capacity().ge(100), "large")
            .when(Wagon::capacity().ge(4), "medium")
            .default("small")
    };
    let per_label = Query::<Wagon>::new()
        .group_by(label())
        .select((label(), func::count(), func::sum(seats())))
        .order_by([label().asc()]);
    let rows = db.rows(&per_label).await.unwrap();
    assert_eq!(
        rows,
        [
            ("large".to_owned(), 2, Some(0)),
            ("medium".to_owned(), 2, Some(54)),
            ("small".to_owned(), 2, Some(3))
        ]
    );
    let first = Query::<Stop>::new()
        .select(
            func::case()
                .when(Stop::rank().eq(1), Stop::arrives_at())
                .end(),
        )
        .order_by([Stop::id().asc()]);
    assert!(db.rows(&first).await.unwrap().iter().all(|r| r.0.is_some()));

    // A relation's aggregate of an expression: the seats of each train.
    let per_train = Query::<Train>::new()
        .select((
            Train::id().raw(),
            Train::wagons().sum(|w| {
                func::case()
                    .when(w.kind().eq("seats"), w.capacity())
                    .default(0)
            }),
        ))
        .order_by([Train::id().asc()]);
    let rows = db.rows(&per_train).await.unwrap();
    assert_eq!(rows, [(1, Some(6)), (2, Some(0)), (3, Some(50))]);

    // An update by a case: the small wagons get ten seats.
    let update = Update::<Wagon>::new()
        .filter(Wagon::kind().eq("seats"))
        .set(
            Wagon::capacity(),
            func::case()
                .when(Wagon::capacity().lt(10), 10)
                .default(Wagon::capacity()),
        );
    assert_eq!(db.execute(&update).await.unwrap(), 3);
    let capacities = Query::<Wagon>::new()
        .filter(Wagon::kind().eq("seats"))
        .select(Wagon::capacity())
        .order_by([Wagon::id().asc()]);
    let rows = db.rows(&capacities).await.unwrap();
    assert_eq!(rows, [(10,), (10,), (50,)]);
}

/// `COUNT(*) FILTER (WHERE …)`: per journey, its reservations and those
/// booked; through a relation, an `EXISTS`.
#[zeste::test(seed = "../../seed.sql")]
async fn aggregates_with_a_filter(t: Test) {
    let db = t.db.clone();
    let per_journey = Query::<Reservation>::new()
        .group_by(Reservation::journey_id())
        .select((
            Reservation::journey_id().raw(),
            func::count(),
            func::count().filter(Reservation::status().eq(ReservationStatus::Booked)),
            func::max(Reservation::seat())
                .filter(Reservation::status().eq(ReservationStatus::Booked)),
        ))
        .having(
            func::count()
                .filter(Reservation::status().eq(ReservationStatus::Booked))
                .ge(1),
        )
        .order_by([Reservation::journey_id().asc()]);
    let rows = db.rows(&per_journey).await.unwrap();
    assert_eq!(rows, [(1, 4, 3, Some(2)), (2, 1, 1, None)]);

    let through = Query::<Journey>::new().select((
        func::count(),
        func::count().filter(Journey::stops().any(|s| s.rank().eq(1))),
    ));
    assert_eq!(db.rows(&through).await.unwrap(), [(4, 3)]);
}

/// `time` and `interval` columns: read, written, compared, summed,
/// averaged; the arithmetic of moments and dates.
#[zeste::test(seed = "../../seed.sql")]
async fn times_and_intervals(t: Test) {
    use jiff::civil::{Date, Time};
    use sample::timetable::StopId;
    use zeste::db::types::Interval;
    let db = t.db.clone();
    let time = |text: &str| text.parse::<Time>().unwrap();

    // Read in the models, compared with a value.
    let stop = db
        .first(&Query::<Stop>::new().filter(Stop::id().eq(StopId::new(2))))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stop.dwell, Some(Interval::seconds(930)));
    let early = Query::<Station>::new()
        .filter(Station::opens_at().lt(time("06:00:00")))
        .select(Station::code())
        .order_by([Station::code().asc()]);
    let codes: Vec<String> = db
        .rows(&early)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.0)
        .collect();
    assert_eq!(codes, ["PAR", "REN"]);
    let long = Query::<Stop>::new().filter(Stop::dwell().ge(Interval::minutes(10)));
    assert_eq!(db.count(&long).await.unwrap(), 1);

    // Summed, averaged, the largest; in seconds.
    let totals = Query::<Stop>::new().select((
        func::sum(Stop::dwell()),
        func::avg(Stop::dwell()),
        func::max(Stop::dwell()),
    ));
    let rows = db.rows(&totals).await.unwrap();
    assert_eq!(
        rows,
        [(
            Some(Interval::seconds(1050)),
            Some(Interval::seconds(525)),
            Some(Interval::seconds(930))
        )]
    );

    // A moment minus a moment, plus an interval; a time plus one; a date
    // and days.
    let j200 = Query::<Journey>::new().filter(Journey::code().eq("J200"));
    let select = j200.clone().select((
        Journey::arrives_at() - Journey::departs_at(),
        (Journey::arrives_at() - Journey::departs_at()).epoch(),
        Journey::departs_at() + Interval::minutes(90),
        (Journey::arrives_at() - Journey::departs_at()) * 0.5,
        -(Journey::arrives_at() - Journey::departs_at()),
    ));
    let rows = db.rows(&select).await.unwrap();
    let (length, seconds, later, half, negative) = rows[0];
    assert_eq!(length, Interval::hours(10));
    assert_eq!(seconds, 36_000.0);
    assert_eq!(later.to_string(), "2030-05-01T23:30:00Z");
    assert_eq!((half, negative), (Interval::hours(5), Interval::hours(-10)));
    let filtered = Query::<Journey>::new()
        .filter((Journey::arrives_at() - Journey::departs_at()).gt(Interval::hours(5)))
        .select(Journey::code())
        .order_by([Journey::code().asc()]);
    let codes: Vec<String> = db
        .rows(&filtered)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.0)
        .collect();
    assert_eq!(codes, ["J200", "J400"]);

    let day: Date = "1840-09-01".parse().unwrap();
    let paris = Query::<Station>::new().filter(Station::code().eq("PAR"));
    let select = paris.select((
        Station::opens_at() + Interval::minutes(45),
        Station::opens_at() - Interval::hours(6),
        Station::opened() + 7,
        Station::opened() - day,
    ));
    let rows = db.rows(&select).await.unwrap();
    assert_eq!(
        rows,
        [(
            Some(time("06:15:00")),
            Some(time("23:30:00")),
            "1840-09-17".parse().ok(),
            Some(9)
        )]
    );
    let times = j200.select((
        Journey::departs_at().time(),
        Journey::departs_at()
            .in_zone(jiff::tz::get!("Europe/Paris"))
            .time(),
    ));
    assert_eq!(
        db.rows(&times).await.unwrap(),
        [(time("22:00:00"), time("00:00:00"))]
    );

    // Written by an update: a stop stands five minutes longer.
    let longer = Update::<Stop>::new()
        .filter(Stop::dwell().is_not_null())
        .set(Stop::dwell(), Stop::dwell() + Interval::minutes(5));
    assert_eq!(db.execute(&longer).await.unwrap(), 2);
    let set = Update::<Stop>::new()
        .filter(Stop::id().eq(StopId::new(3)))
        .set(Stop::dwell(), Some(Interval::seconds(45)));
    assert_eq!(db.execute(&set).await.unwrap(), 1);
    let all = Query::<Stop>::new()
        .select(Stop::dwell())
        .order_by([Stop::id().asc()]);
    assert_eq!(
        db.rows(&all).await.unwrap(),
        [
            (Some(Interval::seconds(420)),),
            (Some(Interval::seconds(1230)),),
            (Some(Interval::seconds(45)),)
        ]
    );
}

/// Functions of several arguments (`func::call_with`), and a function of
/// the application's, declared once (`zeste::sql_function!`) and created
/// by the network's migrations: called in a filter and a selection, its
/// nullity the argument's.
#[zeste::test(seed = "../../seed.sql")]
async fn functions_declared_and_of_several_arguments(t: Test) {
    use sample::network::folded;
    let db = t.db.clone();
    let trimmed = Query::<Station>::new()
        .filter(Station::id().eq(StationId::new(1)))
        .select(func::call_with::<String, String>(
            "ltrim",
            (Station::name(), "Pa"),
        ));
    assert_eq!(
        db.rows(&trimmed).await.unwrap(),
        vec![("ris Montparnasse".to_owned(),)]
    );

    let paris = Query::<Station>::new().filter(folded(Station::name()).eq("PARIS MONTPARNASSE"));
    assert_eq!(db.count(&paris).await.unwrap(), 1);
    let spelt = Query::<Station>::new()
        .filter(Station::id().eq(StationId::new(6)))
        .select(folded(func::text("  Milàno   centrale ")));
    assert_eq!(
        db.rows(&spelt).await.unwrap(),
        vec![("MILANO CENTRALE".to_owned(),)]
    );
    // A text that may be null: so may its folded text.
    let opened: zeste::query::Typed<String, Null> = folded(Station::code().nullable());
    let _ = opened;
    assert_eq!(folded::FUNCTION.signature(), "folded(text)");
}
