//! [`Ancestry`]: the rows above each start, and [`Walked`], a walk's rows
//! ordered, as keys, pairs or a CTE of [`Ascent`] rows.

use std::marker::PhantomData;

use super::AscentColumns;
use super::rows::StartLevel;
use super::walk::{start_levels, walk_up};
use super::{Ascent, Start, Walk, key};
use crate::key::{KeyOf, Keyed};
use crate::path::{Path, SelectItem, Untyped};
use crate::query::{Cte, CteRows, Query, Select};

/// The rows above some rows of a tree, and those rows themselves unless
/// [`without_self`](Ancestry::without_self): what `Model::ancestry(..)`
/// gives, for `in_sub`.
#[derive(Debug, Clone)]
pub struct Ancestry<M> {
    walk: Walk,
    _m: PhantomData<fn() -> M>,
}

impl<M: Keyed> Ancestry<M> {
    /// The rows above `start`, by the column that holds each row's parent: the
    /// derive's `ancestors_of`.
    pub fn new(parent_column: &'static str, start: impl Into<Start>) -> Ancestry<M> {
        Ancestry {
            walk: Walk::new(parent_column, start.into()),
            _m: PhantomData,
        }
    }

    /// Whether the starting rows are kept (they are by default).
    pub fn include_self(mut self, keep: bool) -> Self {
        self.walk.include_self = keep;
        self
    }

    /// Only the rows strictly above.
    pub fn without_self(self) -> Self {
        self.include_self(false)
    }

    /// At most `n` levels above each starting row (`0`: the row alone).
    pub fn max_up(mut self, n: i64) -> Self {
        self.walk.max_steps = Some(n);
        self
    }

    /// No ancestor nearer the root than level `level` (included).
    pub fn up_to_level(mut self, level: i64) -> Self {
        self.walk.min_level = Some(level);
        self
    }

    /// Only the ancestor at level `level`.
    pub fn at_level(mut self, level: i64) -> Self {
        self.walk.min_level = Some(level);
        self.walk.max_level = Some(level);
        self
    }

    /// The walk, a CTE whose rows are [`Ascent`]s, and the CTEs it needs
    /// (the starting rows' levels, when a level option is given), to
    /// declare first. The rows it keeps are all those walked: see
    /// [`Subtree::ctes`](super::Subtree::ctes).
    pub fn ctes(self, name: &str) -> (Vec<Cte>, Cte<Ascent<M>>) {
        self.walked(name).map_levels()
    }

    fn walked(self, name: &str) -> Walked<M> {
        let walk = self.walk;
        let levels = walk.levels();
        let start = walk.start.cond::<M>();
        let levels = levels.then(|| start_levels::<M>(name, walk.parent_column, start.clone()));
        let cte = walk_up::<M>(name, walk.parent_column, start, walk.max_steps);
        Walked {
            levels,
            cte,
            include_self: walk.include_self,
            min_level: walk.min_level,
            max_level: walk.max_level,
        }
    }

    /// `(start, key)`: each ancestor with the row it was reached from, read
    /// with `db.rows(&…)` as a `Vec<(RegionId, RegionId)>`.
    pub fn with_start(self) -> CteRows<(KeyOf<M>, KeyOf<M>)> {
        self.walked(&format!("{}_walk", M::TABLE))
            .select(|c| vec![c.start().into(), c.key().into()])
    }
}

/// A walk up, with what its other forms keep of it.
struct Walked<M: Keyed> {
    levels: Option<(Cte, Cte<StartLevel<M>>)>,
    cte: Cte<Ascent<M>>,
    include_self: bool,
    min_level: Option<i64>,
    max_level: Option<i64>,
}

impl<M: Keyed> Walked<M> {
    fn map_levels(self) -> (Vec<Cte>, Cte<Ascent<M>>) {
        let before = match self.levels {
            Some((up, levels)) => vec![up, levels.untyped()],
            None => Vec::new(),
        };
        (before, self.cte)
    }

    fn select<R>(self, columns: impl FnOnce(&AscentColumns<M>) -> Vec<SelectItem>) -> CteRows<R> {
        let c = self.cte.c();
        let mut select = self.cte.r().query();
        select.columns = columns(&c);
        if !self.include_self {
            select = select.filter(c.height().gt(0));
        }
        if let Some((up, levels)) = &self.levels {
            // The ancestor's level: its starting row's, less its height.
            let lv = levels.c();
            select = select.join_cte(&levels.r(), lv.start().eq(c.start()));
            let level = lv.level() - c.height();
            if let Some(l) = self.min_level {
                select = select.filter(level.clone().ge(l));
            }
            if let Some(l) = self.max_level {
                select = select.filter(level.le(l));
            }
            select = select.with(up).with(levels);
        }
        CteRows::new(select.with(&self.cte))
    }
}

impl<M: Keyed> From<Ancestry<M>> for Select {
    fn from(walk: Ancestry<M>) -> Select {
        walk.walked(&format!("{}_walk", M::TABLE))
            .select::<Untyped>(|c| vec![c.key().into()])
            .into()
    }
}

/// `start` and its ancestors, as a CTE.
pub fn ancestors<M: Keyed>(
    name: &str,
    parent_column: &'static str,
    ids: impl Into<Start>,
) -> Cte<Ascent<M>> {
    Ancestry::<M>::new(parent_column, ids).ctes(name).1
}

/// For each of `ids`, its ancestors from the root and itself, with the
/// value of `column`: `(start, height, key, value)`, the root first
/// (`height` decreasing). What a row's path is made of: a loader groups
/// it by `start`.
pub fn paths<M: Keyed, T>(
    parent_column: &'static str,
    ids: impl Into<Start>,
    column: Path<T>,
) -> Query<M, (KeyOf<M>, i64, KeyOf<M>, T)> {
    let up = ancestors::<M>(&format!("{}_path", M::TABLE), parent_column, ids);
    let c = up.c();
    Query::<M>::all()
        .with(&up)
        .join_cte(&up.r(), key::<M>().eq(c.key()))
        .order_by([c.start().asc(), c.height().desc()])
        .select((c.start(), c.height(), key::<M>(), column))
}
