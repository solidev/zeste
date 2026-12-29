//! [`Visit`]: the plugin's model, a row per call, and its domain: its
//! table and migrations, applied with the application's.

use zeste::migrations::Domain;
use zeste::prelude::*;

use crate::Money;

// ANCHOR: model
/// A call the plugin kept.
#[derive(Debug, Clone, Model)]
#[model(table = "visits_visit")]
pub struct Visit {
    pub id: VisitId,
    /// The path called (`/stations/12`).
    pub path: String,
    /// What the call cost: a column of the crate's own type.
    #[column(sql = "bigint")]
    pub spent: Money,
}

/// The plugin's domain: its table, its migrations in the crate's
/// `migrations/` folder (`zeste make`, run in an application that installs
/// the plugin, writes them there).
pub fn migrations() -> Domain {
    zeste::migrations::domain!("visits", vec![zeste::schema::Table::of::<Visit>()])
}
// ANCHOR_END: model

// ANCHOR: query
/// The visits that cost more than a hundred: the crate's type compared in
/// a query, as an `i64` would be.
pub fn expensive() -> Query<Visit> {
    Query::new().filter(Visit::spent().gt(Money(10_000)))
}
// ANCHOR_END: query
