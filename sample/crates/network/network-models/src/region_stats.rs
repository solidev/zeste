//! RegionStats: the materialized view `network_region_stats`.

use zeste::prelude::*;

/// Each region's stations and platforms: the materialized view
/// `network_region_stats` (`sql/region_stats.sql`), not a table, so in no
/// list of the domain's tables. Read as any model; refreshed by the job
/// `zeste.refresh_view` (`sample/src/jobs.rs`) or `db.refresh::<RegionStats>()`.
#[derive(Debug, Clone, Model)]
#[model(table = "network_region_stats", pk = "region_id")]
pub struct RegionStats {
    /// The region.
    pub region_id: i64,
    /// Its stations.
    pub stations: i64,
    /// Their platforms.
    pub platforms: i64,
}
