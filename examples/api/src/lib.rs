//! A railway's REST API: what zeste gives a Django REST framework
//! developer, in one crate read top to bottom.
//!
//! ```text
//! src/
//!   models/          a file per table
//!   relations.rs     the relations with the users
//!   regions/         a list a front end reads whole
//!   stations/        filters, parameters, an export, a tried deletion;
//!                    their notes, under them
//!   trains/          a set of actions; their wagons, nested
//!   journeys/        nested outputs, a page of an action's own
//!   reservations/    permission modes, hooks, a cursor
//!   dashboard.rs     a view
//!   signals.rs       endpoints
//!   serve.rs         a server of its own, in actix-web
//!   main.rs          the command line, with a command of its own
//! ```

pub mod dashboard;
pub mod journeys;
pub mod models;
pub mod regions;
pub mod relations;
pub mod reservations;
pub mod shared;
pub mod signals;
pub mod stations;
pub mod trains;

use zeste::api::cors::Cors;
use zeste::api::export::Csv;
use zeste::api::{Api, Throttle};
use zeste::export::{Style, Xlsx};
use zeste_auth::Auth;
use zeste_auth::models::User;

/// The network: its regions, its stations.
fn network() -> Api {
    Api::new("network")
        .resource::<regions::RegionResource>()
        .resource::<stations::StationResource>()
        .resource::<stations::NoteResource>()
        .resource::<trains::TrainResource>()
        .resource::<trains::WagonResource>()
}

/// The timetable: the journeys, who travels, the figures.
// ANCHOR: mount
fn timetable() -> Api {
    Api::new("timetable")
        .resource::<journeys::JourneyResource>()
        .resource::<journeys::BoardResource>()
        .resource::<reservations::ReservationResource>()
        .view::<dashboard::Dashboard>()
        .endpoint(signals::departed)
        .endpoint(signals::other)
}
// ANCHOR_END: mount

// ANCHOR: sign-in
/// How users sign in: zeste-auth's tokens. An address to mail to is not
/// asked, so no code nor reset by mail.
fn auth() -> Auth<User> {
    Auth::from_env()
        // Without ZESTE_JWT_SECRET, a secret everyone knows: to try the
        // example, not to deploy it.
        .unwrap_or_else(|_| Auth::new("the example's secret, for development only"))
        .groups(zeste_auth::models::groups())
        .without_codes()
        .without_reset()
}
// ANCHOR_END: sign-in

/// The application.
pub fn app() -> zeste::Application {
    zeste::Application::new("The railway", env!("CARGO_PKG_VERSION"))
        // ANCHOR: auth
        .models(zeste_auth::models::migrations())
        .with(auth())
        // ANCHOR_END: auth
        .models(models::migrations())
        .relations(relations::relations())
        .relations(relations::journeys::relations())
        .api(network())
        .api(timetable())
        // The origins of ZESTE_CORS_ORIGINS, none without it.
        .with(Cors::from_env().expect("ZESTE_CORS_*"))
        // ANCHOR: throttle
        .throttle(Throttle::anonymous("100/minute").user("1000/minute"))
        // ANCHOR_END: throttle
        // Lists as spreadsheets: ?format=xlsx, ?format=csv.
        // ANCHOR: exports
        .with(Xlsx::new().style("count", Style::new().bold().number_format("0")))
        .with(Csv::excel())
    // ANCHOR_END: exports
}
