//! The stations resource.

use zeste::Resource;

use super::{StationIn, StationOut};
use crate::Station;

/// Everyone reads and writes the stations: an example without users. An
/// application says who may (`examples/api`).
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut, input = StationIn, delete)]
#[rule(anyone)]
#[search(Station::name())]
#[ordering(by(id, name), default("name"))]
pub struct StationResource;
