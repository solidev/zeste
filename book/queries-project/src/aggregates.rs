//! queries/aggregates.md

use accounts_models::User;
use booking_models::{Reservation, ReservationStatus};
use fleet_models::{Train, Wagon};
use network_models::Station;
use timetable_models::{Journey, StationDepartures as _, StationStops as _};
use zeste::db::Db;
use zeste::prelude::*;
use zeste::query::func;
use zeste::query::func::Window;

use crate::show;

macro_rules! ids {
    ($db:expr, $name:expr, $model:ty, $q:expr) => {{
        let q: Query<$model> = $q;
        show::cond($name, q.to_sql());
        let ids = $db
            .rows(&q.select(<$model>::id()).order_by([<$model>::id().asc()]))
            .await?;
        show::value($name, ids.into_iter().map(|(id,)| id).collect::<Vec<_>>());
    }};
}

pub async fn all(db: &Db) -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: per-row
    let wagons = || Train::wagons().rows();
    let seated = || Train::wagons().filter(|w| w.kind().ne("freight"));

    let query = Query::<Train>::new()
        .select((
            Train::id(),
            wagons().count(),
            wagons().sum(|w| w.capacity()),
            seated().count(),
            seated().max(|w| w.capacity()),
        ))
        .order_by([Train::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: per-row
    show::sql("aggregates-per-row", query.to_sql());
    show::rows("aggregates-per-row", rows);

    // ANCHOR: avg
    let query = Query::<Train>::new()
        .select((
            Train::id(),
            wagons().avg(|w| w.capacity()),
            wagons().min(|w| w.capacity()),
            wagons().std_dev(|w| w.capacity()),
            wagons().std_dev_sample(|w| w.capacity()),
        ))
        .order_by([Train::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: avg
    show::sql("aggregates-avg", query.to_sql());
    show::rows("aggregates-avg", rows);

    // ANCHOR: filter-count
    // The stations at least two journeys leave from.
    let busy = Query::<Station>::new().filter(Station::departures().count().ge(2));
    // ANCHOR_END: filter-count
    ids!(db, "aggregates-filter-count", Station, busy);
    // ANCHOR: filter-none
    // The stations from which no planned journey leaves.
    let quiet = Query::<Station>::new().filter(
        Station::departures()
            .filter(|j| j.status().eq("planned"))
            .count()
            .eq(0),
    );
    // ANCHOR_END: filter-none
    ids!(db, "aggregates-filter-none", Station, quiet);
    // ANCHOR: filter-expression
    // The trains whose wagons hold more than 100 times their id: a key is
    // not a number to compute with, its `raw()` is.
    let heavy = Query::<Train>::new().filter(
        Train::wagons()
            .rows()
            .sum(|w| w.capacity())
            .gt(Train::id().raw() * 100),
    );
    // ANCHOR_END: filter-expression
    ids!(db, "aggregates-filter-expression", Train, heavy);

    // ANCHOR: through
    let query = Query::<Journey>::new()
        .select((Journey::code(), Journey::train().wagons().count()))
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: through
    show::sql("aggregates-through", query.to_sql());
    show::rows("aggregates-through", rows);
    // ANCHOR: m2m
    let query = Query::<User>::new()
        .select((User::username(), User::groups().count()))
        .order_by([User::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: m2m
    show::rows("aggregates-m2m", rows);

    // ANCHOR: two-relations
    let query = Query::<Station>::new()
        .select((
            Station::id(),
            Station::departures().count(),
            Station::stops().count(),
        ))
        .order_by([Station::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: two-relations
    show::sql("aggregates-two-relations", query.to_sql());
    show::rows("aggregates-two-relations", rows);

    // ANCHOR: grouped
    let wagons = || Train::wagons().rows().grouped();
    let query = Query::<Train>::new()
        .filter(wagons().count().ge(2))
        .select((
            Train::id(),
            wagons().count(),
            wagons().sum(|w| w.capacity()),
        ))
        .order_by([wagons().sum(|w| w.capacity()).desc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: grouped
    show::sql("aggregates-grouped", query.to_sql());
    show::rows("aggregates-grouped", rows);
    // ANCHOR: grouped-filter
    let seats = || Train::wagons().filter(|w| w.kind().eq("seats")).grouped();
    let query = Query::<Train>::new()
        .select((Train::id(), seats().count()))
        .order_by([Train::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: grouped-filter
    show::sql("aggregates-grouped-filter", query.to_sql());
    show::rows("aggregates-grouped-filter", rows);
    // ANCHOR: grouped-m2m
    let query = Query::<User>::new()
        .select((User::username(), User::groups().rows().grouped().count()))
        .order_by([User::id().asc()]);
    // ANCHOR_END: grouped-m2m
    show::sql("aggregates-grouped-m2m", query.to_sql());

    // ANCHOR: whole
    let query = Query::<Wagon>::new()
        .filter(Wagon::kind().ne("freight"))
        .select((
            func::count(),
            func::sum(Wagon::capacity()),
            func::avg(Wagon::capacity()),
            func::min(Wagon::capacity()),
            func::max(Wagon::capacity()),
        ));
    let rows = db.rows(&query).await?;
    let (count, sum, avg, min, max) = rows[0];
    // ANCHOR_END: whole
    show::sql("aggregates-whole", query.to_sql());
    show::value("aggregates-whole", (count, sum, avg, min, max));
    // ANCHOR: whole-empty
    let query = Query::<Wagon>::new()
        .filter(Wagon::kind().eq("nothing"))
        .select((func::count(), func::sum(Wagon::capacity())));
    let rows = db.rows(&query).await?;
    // ANCHOR_END: whole-empty
    show::rows("aggregates-whole-empty", rows);

    // ANCHOR: group-by
    // The journeys with at least two booked reservations, and how many.
    let per_journey = Query::<Reservation>::new()
        .filter(Reservation::status().eq(ReservationStatus::Booked))
        .group_by(Reservation::journey_id())
        .having(func::count().ge(2))
        .select((Reservation::journey_id(), func::count()));

    let rows = db.rows(&per_journey.clone()).await?;
    let groups: i64 = db.count(&per_journey).await?;
    // ANCHOR_END: group-by
    show::sql(
        "aggregates-group-by",
        per_journey.clone().into_select().to_sql(),
    );
    show::sql("aggregates-group-by-count", per_journey.count().to_sql());
    show::value("aggregates-group-by", (rows, groups));

    // ANCHOR: two-keys
    let query = Query::<Reservation>::new()
        .group_by((Reservation::journey_id(), Reservation::status()))
        .select((
            Reservation::journey_id(),
            Reservation::status(),
            func::count(),
        ))
        .order_by([Reservation::journey_id().asc(), Reservation::status().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: two-keys
    show::sql("aggregates-two-keys", query.to_sql());
    show::rows("aggregates-two-keys", rows);
    // ANCHOR: through-relation
    // Reservations per train, the busiest first.
    let query = Query::<Reservation>::new()
        .group_by(Reservation::wagon().train_id())
        .select((Reservation::wagon().train_id(), func::count()))
        .order_by([func::count().desc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: through-relation
    show::sql("aggregates-through-relation", query.to_sql());
    show::rows("aggregates-through-relation", rows);
    // ANCHOR: array-agg
    let query = Query::<Reservation>::new()
        .group_by(Reservation::journey().code())
        .select((
            Reservation::journey().code(),
            func::count(),
            Reservation::wagon_id().array_agg(),
        ))
        .order_by([Reservation::journey().code().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: array-agg
    show::sql("aggregates-array-agg", query.to_sql());
    show::rows("aggregates-array-agg", rows);
    // ANCHOR: string-agg
    let query = Query::<Station>::new()
        .group_by(Station::region_id())
        .select((
            Station::region_id(),
            func::string_agg(Station::code(), ", "),
            Station::city().array_agg(),
        ))
        .order_by([Station::region_id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: string-agg
    show::sql("aggregates-string-agg", query.to_sql());
    show::rows("aggregates-string-agg", rows);

    // ANCHOR: query-filter
    // Django: values("journey").annotate(n=Count("id"),
    //                                    booked=Count("id", filter=Q(status="booked")))
    let query = Query::<Reservation>::new()
        .group_by(Reservation::journey_id())
        .select((
            Reservation::journey_id(),
            func::count(),
            func::count().filter(Reservation::status().eq(ReservationStatus::Booked)),
        ))
        .order_by([Reservation::journey_id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: query-filter
    show::sql("aggregates-query-filter", query.to_sql());
    show::rows("aggregates-query-filter", rows);

    // ANCHOR: case-sum
    // The seats of each train: a sleeper's berths two to a seat.
    let query = Query::<Train>::new()
        .select((
            Train::name(),
            Train::wagons().sum(|w| {
                func::case()
                    .when(w.kind().eq("seats"), w.capacity())
                    .when(w.kind().eq("sleeper"), w.capacity() / 2)
                    .default(0)
            }),
        ))
        .order_by([Train::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: case-sum
    show::sql("aggregates-case-sum", query.to_sql());
    show::rows("aggregates-case-sum", rows);

    // ANCHOR: window
    // Each station's rank in its region by platforms, its region's
    // total, and the platforms of the station ranked before it.
    let by_region = Window::new()
        .partition_by(Station::region_id())
        .order_by([Station::platforms().desc(), Station::id().asc()]);
    let query = Query::<Station>::new()
        .select((
            Station::name(),
            func::rank().over(&by_region),
            func::sum(Station::platforms()).over(&Window::new().partition_by(Station::region_id())),
            func::lag(Station::platforms(), 1).over(&by_region),
        ))
        .order_by([Station::region_id().asc(), Station::platforms().desc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: window
    show::sql("aggregates-window", query.to_sql());
    show::rows("aggregates-window", rows);
    // ANCHOR: running
    // A running total, in the order of the stations' keys.
    let running = Window::new().order_by([Station::id().asc()]);
    let query = Query::<Station>::new()
        .select((
            Station::id(),
            func::row_number().over(&running),
            func::sum(Station::platforms()).over(&running),
        ))
        .order_by([Station::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: running
    show::sql("aggregates-running", query.to_sql());
    show::rows("aggregates-running", rows);
    Ok(())
}
