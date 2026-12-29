//! [`Prefix`]: the hops walked so far from a model, the start of every
//! path (`Station::region()` is a prefix, `.name()` ends it in a column).

use std::marker::PhantomData;

use super::{Path, Typed};
use crate::expr::{Cond, Expr, PathRef};
use crate::meta::{Hop, Model};

/// The start of a path: a starting table and hops, without a column.
/// The generated path structs (`StoragePath`, …) wrap it.
#[derive(Debug, Clone)]
pub struct Prefix {
    root: &'static str,
    hops: Vec<&'static Hop>,
}

impl Prefix {
    /// The start of every path of model `M`: its table, no hop.
    pub fn root<M: Model>() -> Self {
        Self::of(M::TABLE)
    }

    /// The start of a path from `table`, no hop.
    pub fn of(table: &'static str) -> Self {
        Prefix {
            root: table,
            hops: Vec::new(),
        }
    }

    /// The same prefix, one hop further (a relation's method).
    pub fn hop(&self, hop: &'static Hop) -> Self {
        let mut hops = self.hops.clone();
        hops.push(hop);
        Prefix {
            root: self.root,
            hops,
        }
    }

    /// The column `col` at the end of the hops: a path.
    pub fn col<T>(&self, col: &'static str) -> Path<T> {
        self.col_as(col)
    }

    /// [`Prefix::col`], with what is known of the value's absence.
    pub fn col_as<T, N>(&self, col: &'static str) -> Path<T, N> {
        self.key_col(col, None)
    }

    /// [`Prefix::col_as`] for a key column, with the prefix it is sent
    /// with: what the `Model` derive gives its keys.
    pub fn key_col<T, N>(&self, col: &'static str, prefix: Option<&'static str>) -> Path<T, N> {
        Path {
            r: PathRef {
                root: self.root,
                hops: self.hops.clone(),
                col,
            },
            prefix,
            _t: PhantomData,
        }
    }

    /// There is a row at the end of this path that satisfies `inner`.
    /// `inner` is written with paths starting from the table reached.
    pub fn any(&self, inner: Cond) -> Cond {
        Cond::Any {
            root: self.root,
            hops: self.hops.clone(),
            inner: Box::new(inner),
        }
    }

    /// How many rows are at the end of this path, for the current row: a
    /// correlated `COUNT(*)`, usable as a selected value or to order by. The
    /// last relation is the one counted; those before it must be foreign
    /// keys.
    pub fn count(&self) -> Typed<i64> {
        self.aggregate("COUNT", None, None, None)
    }

    /// An aggregate over the rows at the end of this path, for the current
    /// row: a correlated sub-query. `arg` and `filter` are written with
    /// paths starting from the table reached. See [`Related`](super::Related).
    pub fn aggregate<T>(
        &self,
        func: &'static str,
        arg: Option<Expr>,
        filter: Option<Cond>,
        cast: Option<&'static str>,
    ) -> Typed<T> {
        self.aggregate_as(func, arg, filter, cast, false)
    }

    /// [`Prefix::aggregate`], choosing how it is computed: per row, or
    /// `grouped`, for every row at once.
    pub fn aggregate_as<T>(
        &self,
        func: &'static str,
        arg: Option<Expr>,
        filter: Option<Cond>,
        cast: Option<&'static str>,
        grouped: bool,
    ) -> Typed<T> {
        Typed::new(Expr::Aggregate {
            func,
            root: self.root,
            hops: self.hops.clone(),
            arg: arg.map(Box::new),
            filter: filter.map(Box::new),
            cast,
            grouped,
        })
    }
}
