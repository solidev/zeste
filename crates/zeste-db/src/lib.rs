//! zeste-db: run what zeste-query renders.
//!
//! - [`Db`]: a connection pool and the typed reads and writes;
//! - [`Tx`]: a transaction, inside which the same `Db` API runs;
//! - [`FromRow`]: read a model (or a tuple) from a row, by position, in
//!   `Model::COLUMNS` order;
//! - the batch loaders (`load_many`, `load_m2m`, `load_one`): one query for
//!   a whole page instead of one per row;
//! - [`hooks`]: what a model's writes run after (or before) their statement,
//!   with the `Db`: Django's signals;
//! - [`migrations`]: the migrations of each domain, made, checked, applied;
//! - [`schema`]: the DDL of the models, and their comparison with a database;
//! - [`observe`]: what a `Db` tells of its statements and of the tables its
//!   writes changed, to metrics, a cache, the logs;
//! - [`inspect`]: a database read into the state the migrations use;
//! - [`types`] and [`geo`]: the column types beyond the standard library's,
//!   `jiff`'s and `serde_json`'s.
//!
//! Only one engine is compiled at a time; `postgres` is the only one written.

#![warn(missing_docs)]
// No new panic in the code a request or a job runs (the book, "Working on
// zeste"): each one left says why it cannot happen, where it is allowed.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

mod error;

#[cfg(feature = "postgres")]
pub mod hooks;
pub mod locks;
pub mod settings;
pub mod testing;

#[cfg(feature = "postgres")]
pub mod choices;
#[cfg(feature = "postgres")]
mod postgres;

/// The driver's types a column type of one's own is read with: what
/// `#[derive(TextChoices)]` implements.
#[cfg(feature = "postgres")]
pub use tokio_postgres::types as postgres_types;

/// How a column type of one's own is read from a row (the driver's
/// trait, so that the application needs no dependency on it), and the
/// SQL type it is given: `impl FromSql<'_> for Level { .. }`.
#[cfg(feature = "postgres")]
pub use tokio_postgres::types::{FromSql, Type};

pub use error::{Constraint, Error};
#[doc(hidden)]
pub use postgres::Reads;
#[cfg(feature = "postgres")]
pub use postgres::cluster::{Cluster, Position};
#[cfg(feature = "postgres")]
pub use postgres::statement::{self, Checked, Statement};
pub use postgres::{
    Batches, Chunks, Db, FromColumn, FromPartialRow, FromRow, Id, InvalidKey, Listener, Locals,
    NestedRow, Nests, Partial, PartialModel, PoolStatus, Recording, Row, Rows, ToLocal, Tx, files,
    fixtures, geo, get, inspect, migrations, nested, observe, record, schema, types, wrote,
};
pub use serde_json;
/// The crates a model's column types come from: dates and times, JSON.
pub use zeste_query::jiff;
