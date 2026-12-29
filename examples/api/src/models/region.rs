//! Region: the table `railway_region`.

use super::Station;
use zeste::prelude::*;

/// A region of the network.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_region")]
#[reverse(name = stations, model = Station, fk = "region_id")]
pub struct Region {
    pub id: RegionId,
    #[column(max_length = 100, unique)]
    pub name: String,
}
