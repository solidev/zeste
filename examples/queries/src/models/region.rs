//! The regions of the network, one within another.

use zeste::prelude::*;

/// A region: Bretagne, in France.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_region")]
pub struct Region {
    pub id: RegionId,
    #[column(max_length = 100, unique)]
    pub name: String,
    /// The region it is in.
    #[fk(Region, on_delete = restrict)]
    pub parent_id: Option<RegionId>,
}
