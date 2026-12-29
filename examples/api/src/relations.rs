//! The relations along the keys that name their table: the stations'
//! managers and the journeys' staff are users. In an application cut in
//! crates, this is a crate that sees the railway and the accounts.
//!
//! One is written as a derive, the other by the macro that declares
//! several.

use zeste_auth::models::User;

use crate::models::{Journey, Station};

// ANCHOR: derive
/// The station's manager.
#[derive(zeste::Relation)]
#[relation(from = Station, key = manager_id, to = User, name = manager, back = managed_stations)]
pub struct StationManagerRelation;
// ANCHOR_END: derive

/// The relations of the journeys.
pub mod journeys {
    use super::{Journey, User};

    // ANCHOR: macro
    zeste::relations! {
        /// The journey's driver.
        Journey.driver_id -> User as driver,
            /// The journeys a user drives.
            back driven_journeys;
        /// Who checks the tickets.
        Journey.controller_id -> User as controller;
    }
    // ANCHOR_END: macro
}

// ANCHOR: list
pub fn relations() -> Vec<zeste::schema::Relation> {
    vec![StationManagerRelation::declared()]
}
// ANCHOR_END: list
