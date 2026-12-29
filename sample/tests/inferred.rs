//! The rows of a query that selects columns, inferred.

mod common;

use zeste::testing::Test;

use network_models::{Station, StationId};
use zeste::prelude::*;

#[zeste::test(seed = "../seed.sql")]
async fn rows_are_inferred(t: Test) {
    let db = t.db.clone();
    let query = Query::<Station>::new()
        .filter(Station::id().eq(StationId::new(1)))
        .select((Station::name(), Station::platforms()));
    let rows = db.rows(&query).await.unwrap();
    let (name, platforms): &(String, i32) = &rows[0];
    assert!(!name.is_empty() && *platforms > 0);
}
