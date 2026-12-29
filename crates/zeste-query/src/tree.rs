//! Trees: a model whose rows point to their parent.
//!
//! Recursive queries, written once here for any such model. The `Model`
//! derive exposes them on a model declared `tree = "<parent column>"`.
//!
//! - [`Tree`]: every row with its depth and its path from the root, to list
//!   the rows depth-first;
//! - [`Subtree`], [`Ancestry`]: for some rows, the rows below or above
//!   each of them, as a sub-query of keys, as `(start, key)` pairs, or as
//!   a CTE to join, whose rows are a [`Descent`] or an [`Ascent`]: its
//!   columns typed (`below.c().key()`, a `RegionId`).
//!
//! [`Tree`], `Walk` (what both walks share) and the helpers of the CTEs'
//! columns are here; then `rows.rs` (the rows of a walk's CTE), `start.rs`
//! (where a walk starts), `walk.rs` (the recursive CTEs), `subtree.rs` and
//! `ancestry.rs` (the walks down and up).

mod ancestry;
mod rows;
mod start;
mod subtree;
mod walk;

pub use ancestry::{Ancestry, ancestors, paths};
pub use rows::{Ascent, AscentColumns, Descent, DescentColumns, StartLevelColumns};
pub use start::{SelectedKey, Start, TreeStart};
pub use subtree::{Subtree, descendants};

/// A model that is a tree (`#[model(tree = "parent_id")]`): the column
/// that holds a row's parent. What grants that walk the tree read
/// (`grants(.., down(..))`).
#[diagnostic::on_unimplemented(
    message = "`down(..)` walks the target's tree: `{Self}` is not one, #[model(tree = \"parent_id\")]",
    label = "not a tree"
)]
pub trait TreeModel {
    /// The column of a row's parent.
    const PARENT: &'static str;
}

use std::marker::PhantomData;

use crate::expr::{Cond, Expr};
use crate::key::{KeyOf, Keyed};
use crate::meta::Model;
use crate::path::{NotNull, Null, Nullity, OrderItem, Path, Prefix, Typed, Untyped};
use crate::query::{Cte, CteRef, Query};
use crate::row::cte_column;

/// The model's key, typed by it (`RegionId`).
fn key<M: Keyed>() -> Path<KeyOf<M>> {
    Prefix::root::<M>().col(M::PK)
}

/// The model's key as an untyped column: what the starting keys are
/// compared with, whatever their type.
fn raw_key<M: Model>() -> Path<crate::Untyped> {
    Prefix::root::<M>().col(M::PK)
}

/// The parent column: a key of the same model, null for a root.
fn parent<M: Keyed>(column: &'static str) -> Path<KeyOf<M>, Null> {
    Prefix::root::<M>().col_as(column)
}

fn infix<T, N>(left: Expr, op: &'static str, right: Expr) -> Typed<T, N> {
    Typed::new(Expr::Infix(Box::new(left), op, Box::new(right)))
}

/// The row was not met yet on the way from `start`. Without it, a row that
/// is its own ancestor (nothing in the database forbids it) would be
/// followed for ever.
fn not_seen<M: Keyed>(seen: Typed<Vec<KeyOf<M>>>) -> Cond {
    Cond::Expr(
        infix::<bool, NotNull>(
            key::<M>().into_expr(),
            "<>",
            seen.wrap::<KeyOf<M>>("ALL({})").into_expr(),
        )
        .into_expr(),
    )
}

fn seen_first<M: Keyed>() -> Typed<Vec<KeyOf<M>>> {
    key::<M>().expr().wrap("ARRAY[{}]")
}

fn seen_next<M: Keyed>(seen: Typed<Vec<KeyOf<M>>>) -> Typed<Vec<KeyOf<M>>> {
    infix(seen.into_expr(), "||", key::<M>().into_expr())
}

/// `e + 1`, the one written in the SQL, not a parameter.
fn plus_one<N>(e: Typed<i64, N>) -> Typed<i64, N> {
    infix(e.into_expr(), "+", Expr::Raw("1"))
}

fn zero() -> Typed<i64> {
    Typed::new(Expr::Raw("CAST(0 AS bigint)"))
}

// --- the rows of a walk ------------------------------------------------------

// --- the whole tree ------------------------------------------------------------

/// Every row of a tree model with where it is in the tree: its depth (0 for
/// a root), the keys from its root down to itself, and the values its
/// ancestors and itself are ordered by among their siblings.
///
/// Ordering a query by [`Tree::asc`] lists the rows depth-first, each
/// row followed by the rows below it, siblings in the chosen order.
///
/// Typed by its model only, not by what siblings are ordered by: a
/// function may choose the order when it runs (by key, by name), and
/// return a `Tree<Client>` whatever it chose.
pub struct Tree<M> {
    cte: Cte,
    _m: PhantomData<fn() -> M>,
}

impl<M> Clone for Tree<M> {
    fn clone(&self) -> Self {
        Tree {
            cte: self.cte.clone(),
            _m: PhantomData,
        }
    }
}

impl<M> std::fmt::Debug for Tree<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tree").field("cte", &self.cte).finish()
    }
}

impl<M: Keyed> Tree<M> {
    /// `order` is what siblings are ordered by, written from the model: a
    /// column, or an expression of it (`CAST(name AS text)`).
    pub fn new<T, N: Nullity>(name: &str, parent_column: &'static str, order: Typed<T, N>) -> Self {
        let cte = Cte::recursive(
            name,
            &["tree_depth", "tree_path", "tree_ordering", "tree_pk"],
            Query::<M>::all()
                .filter(parent::<M>(parent_column).is_null())
                .select((
                    zero(),
                    seen_first::<M>(),
                    order.clone().wrap::<Vec<T>>("ARRAY[{}]"),
                    key::<M>(),
                )),
            |_: &CteRef| {
                let col = |c| cte_column::<(), NotNull>(name, c).into_expr();
                Query::<M>::all()
                    .join_cte(
                        &CteRef::<Untyped>::named(name),
                        parent::<M>(parent_column).eq(Typed::<KeyOf<M>>::new(col("tree_pk"))),
                    )
                    .select((
                        plus_one(Typed::<i64>::new(col("tree_depth"))),
                        seen_next::<M>(Typed::new(col("tree_path"))),
                        infix::<Vec<T>, NotNull>(col("tree_ordering"), "||", order.into_expr()),
                        key::<M>(),
                    ))
            },
        );
        Tree {
            cte,
            _m: PhantomData,
        }
    }

    /// The CTE itself, to declare (`with_tree` does it).
    pub fn cte(&self) -> &Cte {
        &self.cte
    }

    fn column<U>(&self, name: &'static str) -> Typed<U> {
        self.cte.col(name)
    }

    /// The key of the row this entry is about: what a query joins on.
    pub fn key(&self) -> Typed<KeyOf<M>> {
        self.column("tree_pk")
    }

    /// How many rows are above this one.
    pub fn depth(&self) -> Typed<i64> {
        self.column("tree_depth")
    }

    /// The keys from the root to this row.
    pub fn path(&self) -> Typed<Vec<KeyOf<M>>> {
        self.column("tree_path")
    }

    /// The sibling-order values from the root to this row: ordering by it
    /// is depth-first. Their type is **claimed** (`ordering::<String>()`),
    /// not checked: the tree does not hold it, nor whether a value may be
    /// null (`Option<String>` then).
    pub fn ordering<T>(&self) -> Typed<Vec<T>> {
        self.column("tree_ordering")
    }

    /// Depth-first, siblings in their order.
    pub fn asc(&self) -> OrderItem {
        self.ordering::<()>().asc()
    }

    /// The reverse of [`Tree::asc`].
    pub fn desc(&self) -> OrderItem {
        self.ordering::<()>().desc()
    }
}

impl<M: Keyed> Query<M> {
    /// Joins each row to its entry in the tree, to order by it or read its
    /// depth and path. The tree is of the query's model.
    pub fn with_tree(self, tree: &Tree<M>) -> Self {
        self.with(tree.cte())
            .join_cte(&tree.cte().r(), key::<M>().eq(tree.key()))
    }
}

// --- walks of a tree ---------------------------------------------------------

/// What both walks share: where they start and what they keep.
#[derive(Debug, Clone)]
struct Walk {
    parent_column: &'static str,
    start: Start,
    include_self: bool,
    /// At most this many levels from a starting row.
    max_steps: Option<i64>,
    /// Absolute levels kept, the roots at 0, both bounds included.
    min_level: Option<i64>,
    max_level: Option<i64>,
    /// A row matching it is not entered (`Subtree::stop_at`).
    stop: Option<Cond>,
}

impl Walk {
    fn new(parent_column: &'static str, start: Start) -> Walk {
        Walk {
            parent_column,
            start,
            include_self: true,
            max_steps: None,
            min_level: None,
            max_level: None,
            stop: None,
        }
    }

    fn levels(&self) -> bool {
        self.min_level.is_some() || self.max_level.is_some()
    }
}
