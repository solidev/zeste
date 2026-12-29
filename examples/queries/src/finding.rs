//! Paths and conditions (`filter`, `Q`, `__` lookups), aggregates.

use zeste::db::Error;
use zeste::prelude::*;
use zeste::query::func;

use crate::models::{Journey, Region, Station, Wagon};

/// The stations of a region, big or with places for bicycles.
pub async fn of_region(db: &Db, region: &str) -> Result<Vec<Station>, Error> {
    let bicycles = Station::facilities().bicycles().ge(1);
    let query = Query::<Station>::new()
        .filter(Station::region().name().eq(region))
        .filter(Station::platforms().ge(8) | bicycles)
        .order_by([Station::name().asc()]);
    db.all(&query).await
}

/// The stations no journey leaves from.
pub async fn without_departure(db: &Db) -> Result<Vec<Station>, Error> {
    let leaves = Station::departures().any(|journey| journey.id().is_not_null());
    db.all(&Query::<Station>::new().filter(!leaves)).await
}

/// How many stations each region has, and their platforms: `values(..)
/// .annotate(..)`.
pub async fn by_region(db: &Db) -> Result<Vec<(String, i64, Option<i64>)>, Error> {
    let query = Query::<Station>::new()
        .group_by(Station::region().name())
        .select((
            Station::region().name(),
            func::count(),
            func::sum(Station::platforms()),
        ))
        .order_by([Station::region().name().asc()]);
    db.rows(&query).await
}

/// The seats a journey can sell, wagon by wagon.
pub async fn seats(db: &Db, code: &str) -> Result<Option<i64>, Error> {
    let trains = Query::<Journey>::new()
        .filter(Journey::code().eq(code))
        .select(Journey::train_id());
    let query = Query::<Wagon>::new()
        .filter(Wagon::train_id().in_sub(trains))
        .filter(Wagon::kind().ne("restaurant"))
        .select(func::sum(Wagon::capacity()));
    Ok(db.rows(&query).await?.first().and_then(|(seats,)| *seats))
}

/// The regions within another, by name.
pub async fn within(db: &Db, parent: &str) -> Result<Vec<Region>, Error> {
    let query = Query::<Region>::new()
        .filter(Region::parent().name().eq(parent))
        .order_by([Region::name().asc()]);
    db.all(&query).await
}
