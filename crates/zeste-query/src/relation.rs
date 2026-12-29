//! A relation declared apart from its two models: by a crate that sees
//! both, when neither model's crate can name the other
//! (`zeste::relations!`, `#[derive(zeste::Relation)]`).
//!
//! The key is a model's `#[fk(table = "…")]`: its crate cannot name the
//! model it points to. The relation along it, and back, is declared where
//! both models are seen, as traits of that crate (`Station::manager()`,
//! `User::managed_stations()`), and listed for the check of the whole
//! application (`Application::relations`), as models are.

use crate::path::Nullity;

/// A relation declared apart from its models, as the check of the
/// application's schema sees it ([`crate::lint`]): the key it follows,
/// and the names it gives.
///
/// A crate that declares relations lists them as it lists its models:
///
/// ```ignore
/// # // from: examples/api/src/relations.rs#list
/// pub fn relations() -> Vec<zeste::schema::Relation> {
///     vec![StationManagerRelation::declared()]
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relation {
    /// What declares it, as written: `Station.manager_id -> User`.
    pub declared_by: &'static str,
    /// The table of the model that holds the key.
    pub table: &'static str,
    /// The key's column.
    pub column: &'static str,
    /// The table the key points to.
    pub target: &'static str,
    /// The relation along the key (`manager`).
    pub name: &'static str,
    /// The relation back, from the target (`managed_stations`).
    pub back: Option<&'static str>,
}

/// A key a model declares by its target's table (`#[fk(table = "…")]`),
/// by the name of its column (a tuple of [`Ch`](crate::Ch)): what a
/// relation declared apart follows. The `Model` derive implements it for
/// each such key.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no key of this name declared by its table: a relation's `key` is a field of `from` with #[fk(table = \"…\")]",
    label = "not a key of `{Self}` declared by its table",
    note = "a key #[fk(Model, ..)] has its relation already: `name = …` and `reverse = …` there"
)]
pub trait KeyByTable<Name> {
    /// The column.
    const COLUMN: &'static str;
    /// The table it points to.
    const TABLE: &'static str;
    /// The column of that table it points to (`id`).
    const KEY: &'static str;
    /// The field is an `Option`.
    const NULLABLE: bool;
    /// What crossing the key does to a path's nullity `N`: `N` itself
    /// for a key that is always there, `N::OrNull` for an `Option`
    /// (`Along<NotNull>` is the nullity from the model's root).
    type Along<N: Nullity>: Nullity;
}

/// Whether two names are the same, when the code compiles.
#[doc(hidden)]
pub const fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether `names` holds `name`, when the code compiles: a name a
/// relation cannot take on a model that has it already.
#[doc(hidden)]
pub const fn names_hold(names: &[&str], name: &str) -> bool {
    let mut i = 0;
    while i < names.len() {
        if same_name(names[i], name) {
            return true;
        }
        i += 1;
    }
    false
}
