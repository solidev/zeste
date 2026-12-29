//! The rows of a walk's CTE: [`Descent`] (a row below a start) and
//! [`Ascent`] (a row above one), and `StartLevel`, each a `CteRow` whose
//! columns are typed by the model's key.
//!
//! Written by `walk_columns!`, the way `#[derive(Row)]` writes a row; a
//! few by hand (`by_hand!`), for the columns the derive cannot type.

use std::marker::PhantomData;

use crate::key::{KeyOf, Keyed};
use crate::path::{NotNull, Null, Typed};
use crate::row::{CteRow, cte_column};

/// The columns of a walk's CTE read under `alias`, typed: what `cte.c()`
/// gives. One method per column.
macro_rules! walk_columns {
    (
        $(#[$doc:meta])*
        $columns:ident { $( $(#[$cdoc:meta])* $col:ident: $ty:ty, $nullity:ty; )* }
    ) => {
        $(#[$doc])*
        pub struct $columns<M> {
            alias: String,
            _m: PhantomData<fn() -> M>,
        }

        impl<M> Clone for $columns<M> {
            fn clone(&self) -> Self {
                $columns { alias: self.alias.clone(), _m: PhantomData }
            }
        }

        impl<M> std::fmt::Debug for $columns<M> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($columns)).field("alias", &self.alias).finish()
            }
        }

        impl<M: Keyed> $columns<M> {
            fn at(alias: &str) -> Self {
                $columns { alias: alias.to_owned(), _m: PhantomData }
            }
            $(
                $(#[$cdoc])*
                pub fn $col(&self) -> Typed<$ty, $nullity> {
                    cte_column(&self.alias, stringify!($col))
                }
            )*
        }
    };
}

/// A row of a walk down a tree (`Region::descendants(..)`,
/// `descendants_of(..)`, [`Subtree::ctes`](super::Subtree::ctes)): a row reached, with the row
/// its walk started from. Its CTE's columns are [`DescentColumns`]
/// (`below.c().key()`); `db.rows(&below.rows())` reads its rows as
/// `Descent`s.
pub struct Descent<M: Keyed> {
    /// The row the walk started from.
    pub start: KeyOf<M>,
    /// The row reached.
    pub key: KeyOf<M>,
    /// How many levels below `start` (0: the starting row itself).
    pub depth: i64,
    /// Its level from its root (0 for a root), when an option asked for
    /// it (`down_to_level`, `at_level`); `None` otherwise.
    pub level: Option<i64>,
}

walk_columns! {
    /// The columns of a walk down: what `below.c()` gives, each typed.
    DescentColumns {
        /// The row the walk started from.
        start: KeyOf<M>, NotNull;
        /// The row reached: what a query joins on.
        key: KeyOf<M>, NotNull;
        /// How many levels below `start`.
        depth: i64, NotNull;
        /// The level from the root, when an option asked for it.
        level: i64, Null;
        /// The keys met on the way from `start`, itself included: what
        /// keeps a cycle in the data from being walked for ever.
        seen: Vec<KeyOf<M>>, NotNull;
    }
}

impl<M: Keyed> CteRow for Descent<M> {
    type Columns = DescentColumns<M>;
    const NAMES: &'static [&'static str] = &["start", "key", "depth", "level", "seen"];
    const READ: &'static [&'static str] = &["start", "key", "depth", "level"];
    fn columns_of(alias: &str) -> DescentColumns<M> {
        DescentColumns::at(alias)
    }
}

/// A row of a walk up a tree (`Region::ancestors_of(..)`,
/// [`Ancestry::ctes`](super::Ancestry::ctes)): an ancestor reached, with the row its walk started
/// from. Its CTE's columns are [`AscentColumns`] (`up.c().height()`).
pub struct Ascent<M: Keyed> {
    /// The row the walk started from.
    pub start: KeyOf<M>,
    /// The row reached: `start` itself, or one of its ancestors.
    pub key: KeyOf<M>,
    /// Its parent: `None` for a root.
    pub parent: Option<KeyOf<M>>,
    /// How many levels above `start` (0: the starting row itself).
    pub height: i64,
}

walk_columns! {
    /// The columns of a walk up: what `up.c()` gives, each typed.
    AscentColumns {
        /// The row the walk started from.
        start: KeyOf<M>, NotNull;
        /// The row reached: what a query joins on.
        key: KeyOf<M>, NotNull;
        /// Its parent, null for a root.
        parent: KeyOf<M>, Null;
        /// How many levels above `start`.
        height: i64, NotNull;
        /// The keys met on the way from `start`, itself included.
        seen: Vec<KeyOf<M>>, NotNull;
    }
}

impl<M: Keyed> CteRow for Ascent<M> {
    type Columns = AscentColumns<M>;
    const NAMES: &'static [&'static str] = &["start", "key", "parent", "height", "seen"];
    const READ: &'static [&'static str] = &["start", "key", "parent", "height"];
    fn columns_of(alias: &str) -> AscentColumns<M> {
        AscentColumns::at(alias)
    }
}

/// The level of each starting row: what a walk with a level option reads
/// first. Never read as rows.
pub(super) struct StartLevel<M>(PhantomData<fn() -> M>);

walk_columns! {
    /// The level of each starting row.
    StartLevelColumns {
        /// The starting row.
        start: KeyOf<M>, NotNull;
        /// Its level from its root.
        level: i64, NotNull;
    }
}

impl<M: Keyed> CteRow for StartLevel<M> {
    type Columns = StartLevelColumns<M>;
    const NAMES: &'static [&'static str] = &["start", "level"];
    fn columns_of(alias: &str) -> StartLevelColumns<M> {
        StartLevelColumns::at(alias)
    }
}

macro_rules! by_hand {
    ($name:ident { $($field:ident),* }) => {
        // By hand: `derive` would require `M: Clone`, `M: Debug`.
        impl<M: Keyed> Clone for $name<M> {
            fn clone(&self) -> Self {
                $name { $($field: self.$field.clone()),* }
            }
        }
        impl<M: Keyed> std::fmt::Debug for $name<M> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($name))$(.field(stringify!($field), &self.$field))*.finish()
            }
        }
        impl<M: Keyed> PartialEq for $name<M> {
            fn eq(&self, other: &Self) -> bool {
                true $(&& self.$field == other.$field)*
            }
        }
        impl<M: Keyed> Eq for $name<M> {}
    };
}

by_hand!(Descent {
    start,
    key,
    depth,
    level
});

by_hand!(Ascent {
    start,
    key,
    parent,
    height
});
