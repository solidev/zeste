//! What the stations' list can be filtered on.

use zeste::FilterSet;
use zeste::prelude::*;

use crate::models::{RegionId, Station};

// ANCHOR: filters
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Station)]
pub struct StationFilters {
    #[filter(path = Station::status())]
    pub status: Option<String>,
    #[filter(path = Station::platforms(), lookup = ge)]
    pub min_platforms: Option<i32>,
    #[filter(path = Station::flags(), lookup = contains)]
    pub flags: Option<Vec<String>>,
    /// Stations of this region.
    #[filter(path = Station::region_id(), alias = "in")]
    pub region: Option<RegionId>,
    /// Stations a journey is still to leave from (or none is).
    #[filter(method = awaiting)]
    pub awaiting: Option<bool>,
}

fn awaiting(query: Query<Station>, awaiting: bool) -> Query<Station> {
    let to_leave = Station::departures().any(|journey| journey.departed().eq(false));
    query.filter(if awaiting { to_leave } else { !to_leave })
}
// ANCHOR_END: filters
