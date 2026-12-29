//! The stations: a column of an enumerated type, a typed `jsonb` one.

use zeste::prelude::*;

use super::{Journey, Region, RegionId};

// ANCHOR: enum-type
/// The state of a record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, EnumType)]
#[enum_type(name = "record_status")] // optional: the enum's name in snake case
pub enum RecordStatus {
    #[default]
    #[choice("OK", "Active")]
    Ok,
    #[choice("KO", "Inactive")]
    Ko,
}
// ANCHOR_END: enum-type

// ANCHOR: json
/// What a station has for its passengers.
#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
#[serde(default)] // the column's default, `{}`, reads as `Default`
pub struct Facilities {
    /// Places for bicycles.
    pub bicycles: i64,
    pub wifi: bool,
}
// ANCHOR_END: json

/// A station.
// ANCHOR: model
#[derive(Debug, Clone, Model)]
#[model(table = "railway_station")]
#[reverse(name = departures, model = Journey, fk = "origin_id")]
pub struct Station {
    pub id: StationId,
    #[column(max_length = 8, unique)]
    pub code: String,
    #[column(max_length = 200)]
    pub name: String,
    #[column(max_length = 100)]
    pub city: String,
    pub platforms: i32,
    #[fk(Region)]
    pub region_id: RegionId,
    #[column(db_default = "'OK'")]
    pub status: RecordStatus,
    // ANCHOR: json-column
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub facilities: Json<Facilities>,
    // ANCHOR_END: json-column
}
// ANCHOR_END: model
