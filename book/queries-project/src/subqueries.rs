//! queries/subqueries.md

use booking_models::{Reservation, ReservationStatus};
use fleet_models::{Train, Wagon};
use network_models::Station;
use timetable_models::{Journey, Stop};
use zeste::db::Db;
use zeste::prelude::*;
use zeste::query::func;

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
    // ANCHOR: exists
    // The stations a journey leaves from.
    let leaving = Query::<Journey>::new()
        .filter(Journey::origin_id().eq(Station::id().outer()))
        .exists();
    let stations = Query::<Station>::new().filter(leaving.clone());
    // ANCHOR_END: exists
    ids!(db, "subqueries-exists", Station, stations);
    // ANCHOR: not-exists
    let stations = Query::<Station>::new().filter(!leaving);
    // ANCHOR_END: not-exists
    ids!(db, "subqueries-not-exists", Station, stations);

    // ANCHOR: two-levels
    // Stations from which a journey leaves that stops somewhere else than at this station.
    let stations = Query::<Station>::new().filter(
        Query::<Journey>::new()
            .filter(
                Journey::origin_id().eq(Station::id().outer())
                    & Query::<Stop>::new()
                        .filter(
                            Stop::journey_id().eq(Journey::id().outer())
                                & Stop::station_id().ne(Station::id().outer()),
                        )
                        .exists(),
            )
            .exists(),
    );
    // ANCHOR_END: two-levels
    ids!(db, "subqueries-two-levels", Station, stations);

    // ANCHOR: same-table
    // The biggest wagon of each train.
    let biggest = Query::<Wagon>::new().filter(
        Wagon::capacity().eq(Query::<Wagon>::new()
            .filter(Wagon::train_id().eq(Wagon::train_id().outer()))
            .scalar(func::max(Wagon::capacity()))),
    );
    // ANCHOR_END: same-table
    ids!(db, "subqueries-same-table", Wagon, biggest);

    // ANCHOR: last-stop
    let last_station = Query::<Stop>::new()
        .filter(Stop::journey_id().eq(Journey::id().outer()))
        .order_by([Stop::rank().desc()])
        .limit(1)
        .scalar(Stop::station_id().expr());

    let query = Query::<Journey>::new()
        .select((Journey::id(), last_station.as_("last_station")))
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: last-stop
    show::sql("subqueries-last-stop", query.to_sql());
    show::rows("subqueries-last-stop", rows);

    // ANCHOR: aggregate
    let max_capacity = Query::<Wagon>::new()
        .filter(Wagon::train_id().eq(Train::id().outer()))
        .scalar(func::max(Wagon::capacity()));
    let query = Query::<Train>::new()
        .select((Train::id(), max_capacity))
        .order_by([Train::id().asc()]);
    let rows = db.rows(&query).await?;
    // ANCHOR_END: aggregate
    show::rows("subqueries-aggregate", rows);

    // ANCHOR: count
    let booked = Query::<Reservation>::new()
        .filter(
            Reservation::journey_id().eq(Journey::id().outer())
                & Reservation::status().eq(ReservationStatus::Booked),
        )
        .scalar_count();

    let query = Query::<Journey>::new()
        .select((Journey::code(), booked.clone()))
        .order_by([Journey::id().asc()]);
    let rows = db.rows(&query).await?;
    let busy = Query::<Journey>::new().filter(booked.ge(2));
    // ANCHOR_END: count
    show::sql("subqueries-count", query.to_sql());
    show::rows("subqueries-count", rows);
    ids!(db, "subqueries-count-filter", Journey, busy);

    // ANCHOR: in-sub
    // The stations from which a planned journey leaves.
    let origins = Query::<Journey>::new()
        .filter(Journey::status().eq("planned"))
        .select(Journey::origin_id());
    let stations = Query::<Station>::new().filter(Station::id().in_sub(origins));
    // ANCHOR_END: in-sub
    ids!(db, "subqueries-in-sub", Station, stations);
    Ok(())
}
