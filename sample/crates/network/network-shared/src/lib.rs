//! What several domains' resources say of a station, and the relations
//! of the network's models with the domains after it ([`mod@relations`]).
//!
//! An api crate does not depend on another api crate: what two of them
//! both need is here, in the domain it is about.

pub mod relations;

pub use relations::relations;

use network_models::Station;

/// A station as another object shows it: enough to name it.
#[zeste::serializer(model = Station, fields(id, code, name, city), mandatory(id, code, name))]
pub struct StationBrief;
