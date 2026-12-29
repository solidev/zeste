//! Region: the table `network_region`.

use crate::Station;
use zeste::prelude::*;

/// A region of the network. Regions are a tree: a country, its regions,
/// their areas.
#[derive(Debug, Clone, Model)]
#[model(table = "network_region", tree = "parent_id")]
#[reverse(name = children, model = Region, fk = "parent_id")]
#[reverse(name = stations, model = Station, fk = "region_id")]
pub struct Region {
    pub id: RegionId,
    #[column(max_length = 100)]
    pub name: String,
    #[fk(Region, on_delete = cascade)]
    pub parent_id: Option<RegionId>,
    /// Takes nothing from the grants of the regions above it (a
    /// manager's excepted): its own grants only.
    #[column(default = false, db_default = "false")]
    pub restricted: bool,
    /// Its outline: a PostGIS multipolygon, GeoJSON in the API.
    #[column(sql = "geography(MultiPolygon,4326)")]
    pub shape: Option<zeste::db::geo::MultiPolygon>,
}
