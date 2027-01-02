//! Fixtures: the rows of tables as JSON, written and read again (Django's
//! `dumpdata` and `loaddata`), in Django's format, so that a fixture
//! Django wrote loads into zeste's tables, and the other way:
//!
//! ```json
//! [{"model": "network_station", "pk": 1, "fields": {"name": "Brest", "region_id": 3}},
//!  {"model": "accounts.user", "pk": 2, "fields": {"username": "ana", "groups": [1]}}]
//! ```
//!
//! - `model` is a table's name, or Django's label (`app.model`, the table
//!   `app_model`);
//! - `fields` are the columns but the key; a key's field may be named as
//!   Django names it (`region` for `region_id`); a many-to-many relation is
//!   the list of the related keys, under the relation's name.
//!
//! `dump.rs` writes them, `load.rs` reads them into the tables: one
//! transaction, a row already there updated, the identities set past the
//! keys loaded; `order.rs` puts each row after those its keys name;
//! `batches.rs` gathers the rows a statement writes.

mod batches;
mod dump;
mod identity;
mod load;
mod order;

pub use dump::dump;
pub(crate) use identity::identity_past;
pub use load::{Loaded, load};

use zeste_query::Table;

use crate::Error;

/// The table a fixture's `model` names: a table's name, or Django's
/// label `app.model` (its table `app_model`), in any case.
fn table_of<'t>(tables: &'t [Table], model: &str) -> Result<&'t Table, Error> {
    let wanted = model.to_ascii_lowercase().replace('.', "_");
    tables
        .iter()
        .find(|t| t.name == model || t.name == wanted)
        .ok_or_else(|| {
            Error::Config(format!(
                "fixtures: `{model}` is no table of the application (a table's name, or Django's \
                 `app.model`)"
            ))
        })
}

/// A name quoted for SQL.
fn q(name: &str) -> String {
    format!("\"{}\"", name.replace('"', ""))
}
