//! Migrations: the schema of each domain, change after change.
//!
//! A domain (the models of one crate) has a folder of migrations. Each is
//! two files:
//!
//! - `0003_family_color.sql`: plain SQL, with in its first lines what it
//!   depends on. It is written by [`make`] and then belongs to whoever
//!   reviews it: statements can be added, a data step, a backfill;
//! - `0003_family_color.state.json`: the schema of the domain once the
//!   migration is applied. It is what the next migration is compared with,
//!   so making one needs no database.
//!
//! [`make`] compares each domain's models with its last recorded state and
//! writes what changed. Where something disappeared and something of the
//! same shape appeared, it asks whether it was renamed ([`Ask`]).
//!
//! [`migrate`] applies what a database has not yet, each migration in a
//! transaction, in an order that respects what each depends on: the one
//! before it in its domain, and the migrations of other domains that create
//! the tables its foreign keys point to.
//!
//! There is no going back: a change is undone by a new migration.
//!
//! A deployed binary has no source tree: the migrations are compiled into
//! it ([`domain!`](crate::migrations::domain)). The folder also has an
//! index of its files, `embedded.rs`, which [`make`] keeps: it is what the
//! compiler reads, so that a new file is seen like a changed one.
//!
//! Its parts: `domains.rs` (a [`Domain`], [`domain!`](crate::migrations::domain)),
//! `file.rs` (the files of a folder, its index), `state.rs` (a schema as a
//! [`State`]), `diff.rs` (the [`Operation`]s from one state to the next, and
//! their SQL), `retype.rs` (a column's change of type), `make.rs`,
//! `checks.rs` (what `zeste check` asks), `apply.rs` (`migrate`, `status`) and
//! `run.rs` (the commands of an application's binary).

mod apply;
mod checks;
mod diff;
mod domains;
mod elsewhere;
mod enums;
mod file;
mod make;
mod order;
mod retype;
mod run;
mod state;

pub use apply::{
    Status, extensions_in_public, migrate, migrate_fake_initial, migrate_only, ordered, status,
};
pub use checks::{clashes, pending_changes, unmigrated};
pub use domains::{Domain, Embedded, INDEX};
pub use elsewhere::misplaced;
pub use enums::{EnumColumn, EnumState, LabelPlace, of_tables as enums_of};
pub use file::{
    Key, Migration, migrations_of, recorded_state, stale_indexes, write_indexes, written,
};
pub use make::{Written, make};
pub use run::{USAGE, only_domains, run};

use std::fmt;

pub use diff::{Ask, NoRename, Operation, Renames, TO_COMPLETE, diff};
pub use state::{
    CheckState, ColumnState, IndexState, ObjectState, ReferenceState, State, TableState,
    UniqueState,
};

use crate::Error;

pub use crate::__migrations_domain as domain;

fn failed(message: impl fmt::Display) -> Error {
    Error::Config(format!("migrations: {message}"))
}
