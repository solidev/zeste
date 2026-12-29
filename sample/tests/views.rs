//! A materialized view of the railway (`network_region_stats`, read as
//! `RegionStats`): made by the network's migrations, empty until it is
//! refreshed (the seed came after it), refreshed without blocking its
//! readers, by `db.refresh` or by its job.

use network_models::RegionStats;
use zeste::prelude::*;
use zeste::testing::Test;

async fn stats(db: &Db) -> Vec<(i64, i64, i64)> {
    let query = Query::<RegionStats>::new().order_by([RegionStats::region_id().asc()]);
    db.all(&query)
        .await
        .unwrap()
        .into_iter()
        .map(|s| (s.region_id, s.stations, s.platforms))
        .collect()
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn a_materialized_view_refreshed(t: Test) {
    // Made by the migrations before the seed's rows: empty until refreshed.
    assert!(stats(&t.db).await.is_empty());
    t.db.refresh::<RegionStats>().await.unwrap();
    let first = stats(&t.db).await;
    assert_eq!(first[0], (1, 1, 28));
    assert_eq!(first.iter().find(|s| s.0 == 3), Some(&(3, 2, 10)));
    t.db.execute_sql(
        "UPDATE network_station SET platforms = platforms + 1 WHERE region_id = 3",
        &[],
    )
    .await
    .unwrap();
    // Not yet: a view is what it was at its last refresh.
    assert_eq!(
        stats(&t.db).await.iter().find(|s| s.0 == 3),
        Some(&(3, 2, 10))
    );
    t.db.refresh::<RegionStats>().await.unwrap();
    assert_eq!(
        stats(&t.db).await.iter().find(|s| s.0 == 3),
        Some(&(3, 2, 12))
    );
}
