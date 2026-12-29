//! The relations of the network's models with the models of a domain
//! after it, which `network-models` cannot name: declared here, where
//! both are seen, and listed for the check of the application
//! (`app()`, `.relations(network_shared::relations())`).
//!
//! The station's key to its manager is written by its table in
//! `network-models` (`#[fk(table = "accounts_user")]`). Each relation
//! comes as traits of this crate, to bring into scope where it is used:
//!
//! ```ignore
//! use network_shared::relations::StationManager as _;
//! Station::manager().username()
//! ```

use accounts_models::User;
use network_models::Station;

zeste::relations! {
    /// The user who manages the station, if it has one.
    Station.manager_id -> User as manager,
        /// The stations the user manages.
        back managed_stations;
}
