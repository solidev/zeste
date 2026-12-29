//! [`Subtree`]: the rows below each start, as keys, `(start, key)` pairs
//! or a CTE of [`Descent`] rows.

use std::marker::PhantomData;

use super::DescentColumns;
use super::walk::start_levels;
use super::{Descent, Start, Walk, key, not_seen, parent, plus_one, seen_first, seen_next, zero};
use crate::expr::{Cond, Expr};
use crate::key::{KeyOf, Keyed};
use crate::path::{Null, SelectItem, Typed, Untyped};
use crate::query::{Cte, CteRef, CteRows, Query, Select};

/// The rows below some rows of a tree, and those rows themselves unless
/// [`without_self`](Subtree::without_self): what `Model::subtree(..)`
/// gives. A sub-query carrying its recursive CTEs, of the rows' keys:
/// `Product::family_id().in_sub(Family::subtree(ids))`, at any depth, one
/// walk of the tree. Options narrow it.
#[derive(Debug, Clone)]
pub struct Subtree<M> {
    walk: Walk,
    _m: PhantomData<fn() -> M>,
}

impl<M: Keyed> Subtree<M> {
    /// The rows below `start`, by the column that holds each row's parent: the
    /// derive's `descendants_of`.
    pub fn new(parent_column: &'static str, start: impl Into<Start>) -> Subtree<M> {
        Subtree {
            walk: Walk::new(parent_column, start.into()),
            _m: PhantomData,
        }
    }

    /// Whether the starting rows are kept (they are by default).
    pub fn include_self(mut self, keep: bool) -> Self {
        self.walk.include_self = keep;
        self
    }

    /// Only the rows strictly below.
    pub fn without_self(self) -> Self {
        self.include_self(false)
    }

    /// At most `n` levels below each starting row (`0`: the row alone).
    pub fn max_down(mut self, n: i64) -> Self {
        self.walk.max_steps = Some(n);
        self
    }

    /// Nothing deeper than level `level`, the roots at 0 (included).
    pub fn down_to_level(mut self, level: i64) -> Self {
        self.walk.max_level = Some(level);
        self
    }

    /// Only the rows at level `level`.
    pub fn at_level(mut self, level: i64) -> Self {
        self.walk.min_level = Some(level);
        self.walk.max_level = Some(level);
        self
    }

    /// The walk does not enter a row matching `cond`, nor what is below it:
    /// with a starting condition, each row is reached from its nearest
    /// starting row (`subtree_where(has_x).stop_at(has_x)`: the rows that
    /// take their value from each).
    pub fn stop_at(mut self, cond: Cond) -> Self {
        self.walk.stop = Some(cond);
        self
    }

    /// The walk itself, a CTE whose rows are [`Descent`]s, and the CTEs it
    /// needs, to declare first (the starting rows' levels, when a level
    /// option is given). For a join, or to read `start`. The rows it keeps
    /// are all those walked: `without_self` and the level options are
    /// conditions on them, that the walk's other forms apply.
    pub fn ctes(self, name: &str) -> (Vec<Cte>, Cte<Descent<M>>) {
        let walk = self.walk;
        let mut before = Vec::new();
        let levels = walk.levels();
        let start = walk.start.cond::<M>();
        let mut base = Query::<M>::all().filter(start.clone());
        let level: Typed<i64, Null> = if levels {
            let (up, levels) = start_levels::<M>(name, walk.parent_column, start);
            let lv = levels.c();
            base = base.join_cte(&levels.r(), key::<M>().eq(lv.start()));
            before.push(up);
            before.push(levels.untyped());
            lv.level().nullable()
        } else {
            Typed::new(Expr::Raw("CAST(NULL AS bigint)"))
        };
        let (max_steps, max_level, stop) = (walk.max_steps, walk.max_level, walk.stop);
        let parent_column = walk.parent_column;
        let cte = Cte::recursive_rows(
            name,
            base.select((key::<M>(), key::<M>(), zero(), level, seen_first::<M>()))
                .into(),
            move |down: &CteRef<Descent<M>>| {
                let c = down.c();
                let mut step = Query::<M>::all()
                    .join_cte(down, parent::<M>(parent_column).eq(c.key()))
                    .filter(not_seen::<M>(c.seen()));
                if let Some(n) = max_steps {
                    step = step.filter(c.depth().lt(n));
                }
                if let Some(l) = max_level {
                    step = step.filter(c.level().lt(l));
                }
                if let Some(stop) = stop {
                    step = step.filter(Cond::NotTrue(Box::new(stop)));
                }
                step.select((
                    c.start(),
                    key::<M>(),
                    plus_one(c.depth()),
                    plus_one(c.level()),
                    seen_next::<M>(c.seen()),
                ))
                .into()
            },
        );
        (before, cte)
    }

    /// `(start, key)`: each row with the starting row it was reached from,
    /// to join back what a starting row carries (a payload). Read with
    /// `db.rows(&…)`, a `Vec<(RegionId, RegionId)>`, nothing written.
    pub fn with_start(self) -> CteRows<(KeyOf<M>, KeyOf<M>)> {
        self.finish(|c| vec![c.start().into(), c.key().into()])
    }

    /// The walk's rows, their columns chosen, its conditions and its CTEs
    /// declared.
    fn finish<R>(self, columns: impl FnOnce(&DescentColumns<M>) -> Vec<SelectItem>) -> CteRows<R> {
        let (include_self, min_level, max_level) = (
            self.walk.include_self,
            self.walk.min_level,
            self.walk.max_level,
        );
        let (before, cte) = self.ctes(&format!("{}_walk", M::TABLE));
        let c = cte.c();
        let mut select = cte.r().query();
        select.columns = columns(&c);
        if !include_self {
            select = select.filter(c.depth().gt(0));
        }
        if let Some(l) = min_level {
            select = select.filter(c.level().ge(l));
        }
        if let Some(l) = max_level {
            select = select.filter(c.level().le(l));
        }
        for cte in &before {
            select = select.with(cte);
        }
        CteRows::new(select.with(&cte))
    }
}

impl<M: Keyed> From<Subtree<M>> for Select {
    fn from(walk: Subtree<M>) -> Select {
        walk.finish::<Untyped>(|c| vec![c.key().into()]).into()
    }
}

/// The plain walks as CTEs, as the `Model` derive names them: `start` and
/// its descendants.
pub fn descendants<M: Keyed>(
    name: &str,
    parent_column: &'static str,
    ids: impl Into<Start>,
) -> Cte<Descent<M>> {
    Subtree::<M>::new(parent_column, ids).ctes(name).1
}
