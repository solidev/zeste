//! Station: the table `railway_station`.

use super::{Journey, Note, Region, RegionId, Train, tracked};
use jiff::civil::Date;
use zeste::db::geo::Point;
use zeste::prelude::*;

/// A station. Its manager is a user: the key names the users' table, and
/// `crate::relations` declares the relation along it, `Station::manager()`.
/// An application cut in crates writes it so, when its users come after its
/// stations.
#[zeste::with_fields(tracked)]
#[derive(Debug, Clone, Model)]
#[model(table = "railway_station")]
#[reverse(name = notes, model = Note, fk = "station_id")]
#[reverse(name = trains, model = Train, fk = "station_id")]
#[reverse(name = departures, model = Journey, fk = "origin_id")]
#[reverse(name = arrivals, model = Journey, fk = "destination_id")]
pub struct Station {
    pub id: StationId,
    #[column(max_length = 8, unique)]
    pub code: String,
    #[column(max_length = 200)]
    pub name: String,
    #[column(max_length = 100)]
    pub city: String,
    /// `open` or `closed`.
    #[column(max_length = 10, db_default = "'open'", index)]
    pub status: String,
    #[column(db_default = "0")]
    pub platforms: i32,
    pub opened: Option<Date>,
    /// Where it is: a PostGIS point.
    #[column(sql = "geography(Point,4326)")]
    pub position: Option<Point>,
    #[fk(Region, on_delete = restrict)]
    pub region_id: RegionId,
    // ANCHOR: table-key
    #[fk(table = "auth_user", on_delete = set_null)]
    pub manager_id: Option<zeste::table_key!("auth_user")>,
    // ANCHOR_END: table-key
}
