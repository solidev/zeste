//! SQL written by hand, its types said.

use zeste::db::{Error, Statement};
use zeste::prelude::*;

// ANCHOR: statement
pub static BOOKED: Statement<(i64,), (String, i32)> = Statement::new(
    "booked",
    "SELECT s.name, count(*)::int4 \
     FROM railway_reservation r \
     JOIN railway_journey j ON j.id = r.journey_id \
     JOIN railway_station s ON s.id = j.origin_id \
     WHERE j.train_id = $1 GROUP BY s.name ORDER BY s.name",
);

/// The seats booked on a train, by the station it leaves from.
pub async fn booked(db: &Db, train: i64) -> Result<Vec<(String, i32)>, Error> {
    db.fetch(&BOOKED, (train,)).await
}
// ANCHOR_END: statement
