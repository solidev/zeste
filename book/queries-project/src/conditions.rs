//! queries/conditions.md

use booking_models::{Reservation, ReservationStatus};
use network_models::Station;
use timetable_models::Journey;
use zeste::db::Db;
use zeste::db::jiff::civil::Date;
use zeste::db::jiff::{SignedDuration, Timestamp};
use zeste::prelude::*;
use zeste::query::{func, jiff};

use crate::show;

/// The stations a condition keeps, by id, and its `WHERE`.
macro_rules! stations {
    ($db:expr, $name:expr, $cond:expr) => {{
        let q = Query::<Station>::new().filter($cond);
        show::cond($name, q.to_sql());
        let ids = $db
            .rows(&q.select(Station::id()).order_by([Station::id().asc()]))
            .await?;
        show::value($name, ids.into_iter().map(|(id,)| id).collect::<Vec<_>>());
    }};
}

macro_rules! journeys {
    ($db:expr, $name:expr, $cond:expr) => {{
        let q = Query::<Journey>::new().filter($cond);
        show::cond($name, q.to_sql());
        let codes = $db
            .rows(&q.select(Journey::code()).order_by([Journey::id().asc()]))
            .await?;
        show::value($name, codes.into_iter().map(|(c,)| c).collect::<Vec<_>>());
    }};
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: eq
    let query = Query::<Station>::new().filter(Station::status().eq("open"));
    // ANCHOR_END: eq
    show::cond("conditions-eq", query.to_sql());

    // ANCHOR: value
    let at_least = Station::platforms().ge(10); // a value
    // ANCHOR_END: value
    stations!(db, "conditions-value", at_least);
    // ANCHOR: column
    let later = Journey::arrives_at().gt(Journey::departs_at()); // another column
    // ANCHOR_END: column
    journeys!(db, "conditions-column", later);
    // ANCHOR: expression
    let doubled = (Station::platforms() * 2).gt(30); // an expression
    // ANCHOR_END: expression
    stations!(db, "conditions-expression", doubled);
    // ANCHOR: function
    let to_come = Journey::departs_at().gt(func::now()); // an SQL function
    // ANCHOR_END: function
    journeys!(db, "conditions-function", to_come);
    // ANCHOR: widths
    let n: i64 = 10;
    let wide = Station::platforms().ge(n); // an i32 column, an i64 value
    let columns = Station::platforms().gt(Station::id().raw()); // an integer and a bigint
    // ANCHOR_END: widths
    stations!(db, "conditions-widths", wide & columns);

    // ANCHOR: day
    let day = "2030-05-01T00:00:00Z".parse::<Timestamp>()?;
    let on_that_day =
        Journey::departs_at().ge(day) & Journey::departs_at().lt(day + SignedDuration::from_hours(24));
    // ANCHOR_END: day
    journeys!(db, "conditions-day", on_that_day);
    // ANCHOR: month
    // Django: filter(departs_at__month=5)
    let in_may = Journey::departs_at().month().eq(5);
    // ANCHOR_END: month
    journeys!(db, "conditions-month", in_may);
    // ANCHOR: zone
    let local_day = Journey::departs_at().in_zone(jiff::tz::get!("Europe/Paris")).date();
    // ANCHOR_END: zone
    let rows: Vec<(String, Date)> = db
        .rows(
            &Query::<Journey>::new()
                .select((Journey::code(), local_day))
                .order_by([Journey::id().asc()])
                .limit(2)
                .into_select(),
        )
        .await?;
    show::rows("conditions-zone", rows);

    // ANCHOR: and-or
    let open_and =
        Station::status().eq("open") & (Station::city().eq("Paris") | Station::platforms().ge(10));
    // ANCHOR_END: and-or
    stations!(db, "conditions-and-or", open_and);
    // ANCHOR: not
    let not_open = !Station::status().eq("open");
    // ANCHOR_END: not
    stations!(db, "conditions-not", not_open);
    // ANCHOR: twice
    let query = Query::<Station>::new()
        .filter(Station::status().eq("open"))
        .filter(Station::platforms().ge(10));
    // ANCHOR_END: twice
    show::cond("conditions-twice", query.to_sql());

    // ANCHOR: reusable
    fn is_booked() -> Cond {
        Reservation::status().eq(ReservationStatus::Booked)
    }

    let on_journey_1 =
        Query::<Reservation>::new().filter(is_booked() & Reservation::journey_id().eq(1));
    // ANCHOR_END: reusable
    show::cond("conditions-reusable", on_journey_1.to_sql());
    show::value("conditions-reusable", db.count(&on_journey_1).await?);

    // ANCHOR: loop
    let mut any_city = Cond::Const(false);
    for city in ["Paris", "Brest"] {
        any_city = any_city | Station::city().eq(city);
    }
    // ANCHOR_END: loop
    stations!(db, "conditions-loop", any_city);

    // ANCHOR: in
    let codes = Station::code().in_(["PAR", "REN", "BRE"]);
    // ANCHOR_END: in
    stations!(db, "conditions-in", codes);
    // ANCHOR: in-empty
    let none = Station::code().in_(Vec::<&str>::new());
    // ANCHOR_END: in-empty
    stations!(db, "conditions-in-empty", none);
    // ANCHOR: in-long
    let many = Station::id().in_(1..=1500);
    // ANCHOR_END: in-long
    let q = Query::<Station>::new().filter(many);
    let sql = q.to_sql()?;
    show::text(
        "conditions-in-long",
        &format!(
            "{}\n-- {} parameter: an array of {} numbers\n",
            sql.text
                .lines()
                .find(|l| l.starts_with("WHERE"))
                .unwrap_or(""),
            sql.params.len(),
            1500
        ),
    );

    // ANCHOR: is-null
    let unopened = Station::opened().is_null();
    let opened = Station::opened().is_not_null();
    // ANCHOR_END: is-null
    stations!(db, "conditions-is-null", unopened);
    stations!(db, "conditions-is-not-null", opened);
    // ANCHOR: eq-none
    let none: Option<Date> = None;
    let empty = Station::opened().eq(none);
    // ANCHOR_END: eq-none
    stations!(db, "conditions-eq-none", empty);
    // ANCHOR: ne
    let not_two = Station::manager_id().ne(2);
    // ANCHOR_END: ne
    stations!(db, "conditions-ne", not_two);
    // ANCHOR: distinct-from
    let not_two = Station::manager_id().distinct_from(2);
    // ANCHOR_END: distinct-from
    stations!(db, "conditions-distinct-from", not_two);
    // ANCHOR: same-opening
    fn same_opening(day: Option<Date>) -> Cond {
        Station::opened().not_distinct_from(day)
    }
    // ANCHOR_END: same-opening
    stations!(db, "conditions-same-opening", same_opening(None));

    // ANCHOR: other-model
    let wrong = Query::<Journey>::new().filter(Station::city().eq("Paris"));
    // ANCHOR_END: other-model
    show::refused(
        "conditions-other-model",
        wrong
            .to_sql()
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default(),
    );
    Ok(())
}
