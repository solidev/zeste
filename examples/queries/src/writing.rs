//! Upserts, an update by an expression.

use zeste::db::Error;
use zeste::prelude::*;

use crate::models::{Station, StationColumn, StationUnique};

/// Creates the station, or gives the one of its code its name; `true`
/// when it was created.
pub async fn put(db: &Db, station: &Station) -> Result<(Station, bool), Error> {
    db.update_or_create(station, StationUnique::Code, &[StationColumn::Name])
        .await
}

/// Many at once, in one statement.
pub async fn load(db: &Db, stations: &[Station]) -> Result<Vec<Station>, Error> {
    let columns = [StationColumn::Name, StationColumn::Platforms];
    let conflicts = Conflicts::update(StationUnique::Code, &columns);
    db.bulk_create_with(stations, conflicts).await
}

/// A platform more to every station of a city: Django's `F`.
pub async fn extend(db: &Db, city: &str) -> Result<u64, Error> {
    let update = Update::<Station>::new()
        .filter(Station::city().eq(city))
        .set(Station::platforms(), Station::platforms() + 1);
    db.execute(&update).await
}
