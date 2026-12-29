//! A plugin written outside zeste's core, with its public API only: the
//! book's "A plugin in its own crate" quotes it, `make lint` builds it and
//! `make test` runs its tests, so that a change of zeste that makes the
//! public API insufficient fails here, not in someone's crate.
//!
//! The plugin, [`Visits`], counts the calls of the API's resources and
//! keeps a row per call in a table of its own:
//!
//! - `money.rs`: [`Money`], a column type of the crate's own;
//! - `model.rs`: [`Visit`], the plugin's model, and its domain
//!   ([`migrations`]), its migrations in `migrations/`;
//! - `plugin.rs`: [`Visits`], the plugin: its settings (typed, and a
//!   resource's `options(visits = false)`), its hook, route, command;
//! - `testing.rs`: [`VisitsTest`], what a test reads (`t.visits()`).

// ANCHOR: extern
// What the derives write, `::zeste::…`, must be zeste's core here: this
// crate depends on `zeste-core`, under the name `zeste`.
extern crate zeste_core as zeste;
// ANCHOR_END: extern

mod model;
mod money;
mod plugin;
#[cfg(feature = "testing")]
mod testing;

pub use model::{Visit, VisitColumn, VisitId, VisitPath, expensive, migrations};
pub use money::Money;
pub use plugin::Visits;
#[cfg(feature = "testing")]
pub use testing::VisitsTest;
