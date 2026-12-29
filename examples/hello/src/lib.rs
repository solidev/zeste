//! The least a zeste application has: a model, its migration, its
//! resource, and the application that puts them together.
//!
//! ```text
//! src/
//!   station.rs     the model: the table `hello_station`
//!   stations/      its resource: what goes out, what comes in, who may
//!   main.rs        the command line: migrate, check, serve
//! migrations/      written by `make`, from the model
//! ```

mod station;
pub mod stations;

pub use station::*;

/// The tables of the application.
pub fn schema() -> Vec<zeste::schema::Table> {
    vec![zeste::schema::Table::of::<Station>()]
}

// ANCHOR: migrations
/// The migrations of those tables, in this crate's `migrations/`.
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("hello", schema())
}
// ANCHOR_END: migrations

// ANCHOR: app
/// The API: its resources.
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("network").resource::<stations::StationResource>()
}

/// The application: its models, its API.
pub fn app() -> zeste::Application {
    zeste::Application::new("Hello", env!("CARGO_PKG_VERSION"))
        .models(migrations())
        .api(api())
}
// ANCHOR_END: app
