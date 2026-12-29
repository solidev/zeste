//! Station: the table `network_station`.

use crate::{Region, RegionId};
use jiff::civil::{Date, Time};
use zeste::prelude::*;

/// A station.
///
/// Its manager is a user, and the accounts are a domain above this one
/// (a user has a home station): the key names the table, its type is the
/// user's key by the table's name, and `network-shared`, which sees both
/// models, declares the relation, `Station::manager()`.
#[derive(Debug, Clone, Model)]
#[model(table = "network_station")]
// What the lists filter on together.
#[index(on(region_id, status))]
// An index the columns alone do not say: written as it follows `ON <table>`.
#[index(name = "network_station_name_lower_idx", sql = "(lower(name))")]
#[check(name = "network_station_platforms_check", sql = "platforms >= 0")]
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
    /// What travellers find there: `wifi`, `bikes`, `lift`…
    #[column(max_length = 20, db_default = "'{}'")]
    pub services: Vec<String>,
    pub opened: Option<Date>,
    #[fk(Region, on_delete = restrict)]
    pub region_id: RegionId,
    // A user's key: `accounts_models::UserId`, which this crate cannot name.
    #[fk(table = "accounts_user", on_delete = set_null)]
    pub manager_id: Option<zeste::table_key!("accounts_user")>,
    /// A photo of the station: its key in the storage.
    #[column(max_length = 500)]
    pub photo: Option<zeste::db::types::File>,
    /// Where it is: a PostGIS point.
    #[column(sql = "geography(Point,4326)")]
    pub position: Option<zeste::db::geo::Point>,
    /// When its doors open in the morning: a time of day, `05:30:00`.
    // A `time` column. Last, where its migration added it: a model is
    // read by the order of its columns (`SELECT *`, the book's "Raw SQL").
    pub opens_at: Option<Time>,
    /// What it offers, beyond its services: a typed JSON column
    /// (`jsonb`), its keys queried by their types.
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub facilities: Json<Facilities>,
}

/// What a station offers: the JSON of its `facilities` column. Keys a
/// row written before them lacks are read as their default, in Rust and
/// in SQL.
#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facilities {
    /// Places to leave a bike.
    #[serde(default)]
    pub bike_places: i64,
    /// The languages spoken at its desk (`fr`, `en`…).
    #[serde(default)]
    pub languages: Vec<String>,
    /// Whether the platforms are reached without steps, when known.
    pub step_free: Option<bool>,
}
pub mod station_status {
    pub const OPEN: &str = "open";
    pub const CLOSED: &str = "closed";
}
