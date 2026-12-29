//! Values computed by the database: cases, window functions.

use zeste::db::Error;
use zeste::prelude::*;
use zeste::query::func::{self, Window};

use crate::models::{Station, Wagon, WagonId};

/// The seats of each wagon: a sleeper's are half its berths.
pub async fn seats(db: &Db) -> Result<Vec<(WagonId, i32)>, Error> {
    // ANCHOR: case
    let seats = func::case()
        .when(Wagon::kind().eq("seats"), Wagon::capacity())
        .when(Wagon::kind().eq("sleeper"), Wagon::capacity() / 2)
        .default(0); // Typed<i32>
    // ANCHOR_END: case
    let query = Query::<Wagon>::new()
        .order_by([Wagon::id().asc()])
        .select((Wagon::id(), seats));
    db.rows(&query).await
}

/// The stations, ranked in their city.
pub async fn ranked(db: &Db) -> Result<Vec<(String, i64, Option<i64>)>, Error> {
    // ANCHOR: window
    let by_city = Window::new()
        .partition_by(Station::city())
        .order_by([Station::platforms().desc()]);
    let query = Query::<Station>::new().select((
        Station::name(),
        func::rank().over(&by_city), // 1 for the biggest of each city
        func::sum(Station::platforms()).over(&by_city), // a running total
    ));
    // ANCHOR_END: window
    db.rows(&query.order_by([Station::id().asc()])).await
}
