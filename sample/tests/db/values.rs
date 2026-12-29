//! Values at their column's width: integers, numbers too wide, a long list
//! as one parameter.

use super::*;

/// A path has the width of its column. What is selected from an
/// `integer` column, computed on it, or its largest value, is read as an
/// `i32`; its sum is a `bigint`. It compares with a number of any width,
/// and with a column of another.
#[zeste::test(seed = "../../seed.sql")]
async fn an_integer_column_is_read_at_its_width(t: Test) {
    let db = t.db.clone();
    // The types say it: before, each of these was an `i64`, and reading
    // what it selects as one failed when a row came.
    let wide: i64 = 2;
    let column: Path<i32> = Station::platforms();
    let more: Typed<i32> = Station::platforms() + 1;
    let twice: Typed<i32> = Station::platforms() * wide;
    let less: Typed<i32> = -Station::platforms();
    let one = Query::<Station>::new()
        .filter(Station::id().eq(StationId::new(1)))
        .select((column, more, twice, less));
    let rows = db.rows(&one).await.unwrap();
    let platforms = rows[0].0;
    assert!(platforms > 0);
    assert_eq!(
        rows[0],
        (platforms, platforms + 1, platforms * 2, -platforms)
    );

    let largest: Aggregate<i32, Null> = func::max(Station::platforms());
    let smallest: Aggregate<i32, Null> = func::min(Station::platforms());
    let total: Aggregate<i64, Null> = func::sum(Station::platforms());
    let whole = Query::<Station>::new().select((largest, smallest, total));
    let rows = db.rows(&whole).await.unwrap();
    let (largest, smallest, total) = rows[0];
    assert!(largest >= smallest && total >= largest.map(i64::from));

    // A number of any width, written the same.
    let small: i16 = 3;
    let mut counts = Vec::new();
    for at_least in [
        Station::platforms().ge(3),
        Station::platforms().ge(3_i64),
        Station::platforms().ge(small),
        Station::platforms().in_([3_i64, 4, 5, 6, 7, 8, 9]),
    ] {
        let query = Query::<Station>::new().filter(at_least);
        counts.push(db.count(&query).await.unwrap());
    }
    assert!(counts[0] > 0, "{counts:?}");
    assert_eq!(counts[0], counts[1]);
    assert_eq!(counts[0], counts[2]);
    assert!(counts[3] <= counts[0]);
    // A column of another width: an `integer` and a `bigint`.
    let more_than_its_key =
        Query::<Station>::new().filter(Station::platforms().gt(Station::id().raw()));
    assert!(db.count(&more_than_its_key).await.unwrap() > 0);
}

/// A long list of values (`in_`): more than PostgreSQL's 65,535
/// parameters a statement. Beyond zeste's `LONG_IN` it is one array
/// (`= ANY($1)`), numbers or texts; the rows are the same as a short list's.
#[zeste::test(seed = "../../seed.sql")]
async fn a_long_list_of_values_is_one_parameter(t: Test) {
    let db = t.db.clone();
    // 70,000 ids, the six stations among them.
    let ids: Vec<StationId> = (1..=70_000).map(Id::new).collect();
    assert_eq!(
        stations(&db, Query::<Station>::new().filter(Station::id().in_(ids))).await,
        stations(&db, Query::new()).await
    );
    let mut codes: Vec<String> = (0..70_000).map(|n| format!("X{n}")).collect();
    codes.push("PAR".to_owned());
    let found = stations(
        &db,
        Query::<Station>::new().filter(Station::code().in_(codes)),
    )
    .await;
    let par = stations(
        &db,
        Query::<Station>::new().filter(Station::code().eq("PAR")),
    )
    .await;
    assert_eq!(found, par);
    // Of another kind than numbers and texts: moments, here. One array too.
    let first = db
        .first(&Query::<Journey>::new().order_by([Journey::id().asc()]))
        .await
        .unwrap()
        .unwrap();
    let mut moments: Vec<_> = (1..=70_000)
        .map(|n| first.departs_at + zeste::db::jiff::SignedDuration::from_secs(n))
        .collect();
    moments.push(first.departs_at);
    let at_those = Query::<Journey>::new().filter(Journey::departs_at().in_(moments));
    // Every second of those 70,000: the same rows as between the two ends.
    let exactly = Query::<Journey>::new()
        .filter(Journey::departs_at().ge(first.departs_at))
        .filter(
            Journey::departs_at()
                .le(first.departs_at + zeste::db::jiff::SignedDuration::from_secs(70_000)),
        );
    assert_eq!(
        db.count(&at_those).await.unwrap(),
        db.count(&exactly).await.unwrap()
    );
    // A list zeste cannot make one array of (it holds a column): beyond
    // PostgreSQL's limit, an error in words, before anything is sent.
    let mut mixed: Vec<zeste::query::Typed<i64>> =
        (1..=70_000).map(zeste::query::func::int).collect();
    mixed.push(Station::region_id().raw().expr());
    let refused = db
        .count(&Query::<Station>::new().filter(Station::id().raw().in_(mixed)))
        .await
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("PostgreSQL takes 65535 at most"),
        "{refused}"
    );
    // The SQL: an array, not 70,000 placeholders; a short list keeps `IN`.
    let long = Query::<Station>::new()
        .filter(Station::id().in_((1..=2_000).map(Id::new).collect::<Vec<StationId>>()))
        .to_sql()
        .unwrap();
    assert!(
        long.text.contains("= ANY(CAST($1 AS bigint[]))"),
        "{}",
        long.text
    );
    let short = Query::<Station>::new()
        .filter(Station::id().in_([Id::new(1), Id::new(2)]))
        .to_sql()
        .unwrap();
    assert!(
        short
            .text
            .contains("IN (CAST($1 AS bigint), CAST($2 AS bigint))"),
        "{}",
        short.text
    );
}

/// A number that does not fit its column. An `integer` column compared with
/// a number beyond an `i32`: no row, not an error.
#[zeste::test(seed = "../../seed.sql")]
async fn a_number_wider_than_its_column(t: Test) {
    let db = t.db.clone();
    let beyond = 99_999_999_999_i64;
    let equal = Query::<Station>::new().filter(Station::platforms().eq(beyond));
    assert_eq!(db.count(&equal).await.unwrap(), 0);
    let below = Query::<Station>::new().filter(Station::platforms().lt(beyond));
    assert_eq!(db.count(&below).await.unwrap(), 6);
    let among = Query::<Station>::new().filter(Station::platforms().in_([beyond, 1]));
    assert!(db.count(&among).await.is_ok());
    let long: Vec<i64> = (0..2_000).map(|n| beyond + n).collect();
    let among = Query::<Station>::new().filter(Station::platforms().in_(long));
    assert_eq!(db.count(&among).await.unwrap(), 0);
}
