//! The queries of a railway and of its library: what the Django ORM does,
//! typed. Every function takes the database and answers rows; the tests
//! run them all, on `seed.sql`.
//!
//! ```text
//! src/
//!   models/       a file per table
//!   finding.rs    paths and conditions, aggregates
//!   rows.rs       a struct read as the rows of a query
//!   computing.rs  cases, window functions
//!   combining.rs  unions, a value beside the models, a recursive CTE
//!   searching.rs  a function of the database, full text, vectors
//!   reading.rs    models read in part, in chunks, as they come
//!   writing.rs    upserts, an update by an expression
//!   statements.rs SQL written by hand, checked by `zeste dbcheck`
//! ```

pub mod combining;
pub mod computing;
pub mod finding;
pub mod models;
pub mod reading;
pub mod rows;
pub mod searching;
pub mod statements;
pub mod writing;

/// The application: its tables and its statements, no API. `zeste check`
/// and `zeste dbcheck` (`cargo run -p queries -- dbcheck`) hold them.
pub fn app() -> zeste::Application {
    zeste::Application::new("The railway's queries", env!("CARGO_PKG_VERSION"))
        .models(zeste_auth::models::migrations())
        .models(models::migrations())
        // ANCHOR: statements
        .statements(vec![&statements::BOOKED])
    // ANCHOR_END: statements
}
