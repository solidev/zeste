//! [`Select`]: a query without its model's type, what the renderer reads
//! (`render.rs`), with where its rows come from (`Source`: a table, a CTE,
//! a union, a derived table) and the joins written by hand.
//!
//! Every typed query ([`Query`], [`Union`], [`Cte`]'s rows) is a `Select`
//! inside; the typing is what the outer types add.

use super::{Cte, CteRef, Found};
use crate::dialect::Dialect;
use crate::error::Error;
use crate::expr::{Cond, Expr};
use crate::path::{OrderItem, SelectItem, SelectList};
use crate::render::{self, Sql};

#[derive(Debug, Clone)]
pub(crate) enum Source {
    Table(&'static str),
    /// A CTE, read under its own name or under an alias.
    Cte {
        name: String,
        alias: Option<String>,
    },
    /// The rows of several queries on the same model, read as that model's
    /// table: `(a UNION b) AS t0`. Without `all`, a row is given once.
    Union {
        table: &'static str,
        parts: Vec<Select>,
        all: bool,
    },
    /// The rows of several queries that select the same columns:
    /// `((a) UNION (b) UNION ALL (c)) AS united(names…)`. Each part says
    /// whether it is joined with `UNION ALL`.
    Rows {
        parts: Vec<(Select, bool)>,
        names: Option<&'static [&'static str]>,
    },
    /// The rows of another query, under a name: `(query) AS name`.
    Derived {
        select: Box<Select>,
        alias: String,
    },
    /// The rows another query found, read as the model's table: its CTE
    /// `found` ([`Query::found_first`](crate::Query::found_first)).
    Found(Found),
}

/// Explicitly written join (to a CTE or a link table). Joins along
/// relations are not written: the resolver infers them from the paths.
#[derive(Debug, Clone)]
pub(crate) struct ExplicitJoin {
    pub table: String,
    pub alias: String,
    pub on: Cond,
}

/// A query without its model's type: where its rows come from, its joins
/// written by hand, its conditions, its columns, its grouping, order and
/// page. What every typed query holds, and what the renderer reads.
#[derive(Debug, Clone)]
pub struct Select {
    pub(crate) source: Source,
    pub(crate) default_columns: &'static [&'static str],
    pub(crate) default_reads: &'static [(&'static str, &'static str)],
    pub(crate) ctes: Vec<Cte>,
    pub(crate) joins: Vec<ExplicitJoin>,
    pub(crate) filters: Vec<Cond>,
    pub(crate) columns: Vec<SelectItem>,
    /// Values added to the default columns, by name. `None`: the value
    /// comes from the source (the branches of a union).
    pub(crate) extras: Vec<(String, Option<Expr>)>,
    pub(crate) group_by: Vec<Expr>,
    pub(crate) having: Vec<Cond>,
    pub(crate) order: Vec<OrderItem>,
    pub(crate) limit: Option<u64>,
    pub(crate) offset: Option<u64>,
    /// The rows locked, and how ([`Query::for_update`](crate::Query::for_update)).
    pub(crate) lock: Option<super::lock::Lock>,
    /// `DISTINCT ON (…)` ([`Query::distinct_on`](crate::Query::distinct_on)).
    pub(crate) distinct_on: super::lock::DistinctOn,
    /// Settings of the server for this read alone (`SET LOCAL`, in the
    /// read's transaction): a vector index's scan (`.vector_scan(..)`).
    pub(crate) settings: Vec<(&'static str, String)>,
    /// Its rows found, then ordered and cut
    /// ([`Query::found_first`](crate::Query::found_first)).
    pub(crate) found_first: bool,
}

impl Select {
    /// The same rows, unordered and unpaginated: what a count or an
    /// estimate reads.
    pub fn without_order(mut self) -> Select {
        self.order.clear();
        self.limit = None;
        self.offset = None;
        self
    }

    pub(crate) fn from_source(source: Source, default_columns: &'static [&'static str]) -> Self {
        Select {
            source,
            default_columns,
            default_reads: &[],
            ctes: Vec::new(),
            joins: Vec::new(),
            filters: Vec::new(),
            columns: Vec::new(),
            extras: Vec::new(),
            group_by: Vec::new(),
            having: Vec::new(),
            order: Vec::new(),
            limit: None,
            offset: None,
            lock: None,
            distinct_on: Vec::new(),
            settings: Vec::new(),
            found_first: false,
        }
    }

    /// The server's settings this read runs with (`SET LOCAL`): its
    /// name, its value.
    pub fn settings(&self) -> &[(&'static str, String)] {
        &self.settings
    }

    /// Adds a condition (successive calls are combined with `AND`).
    pub fn filter(mut self, cond: Cond) -> Self {
        self.filters.push(cond);
        self
    }

    /// Chooses the columns read.
    pub fn columns(mut self, columns: impl SelectList) -> Self {
        self.columns = columns.into_items();
        self
    }

    /// Declares a CTE usable in this query.
    pub fn with<R>(mut self, cte: &Cte<R>) -> Self {
        self.ctes.push(cte.untyped());
        self
    }

    /// Inner join to a CTE.
    pub fn join_cte<R>(mut self, cte: &CteRef<R>, on: Cond) -> Self {
        self.joins.push(ExplicitJoin {
            table: cte.name.clone(),
            alias: cte.read_as().to_owned(),
            on,
        });
        self
    }

    /// `EXISTS (this query)`.
    pub fn exists(self) -> Cond {
        Cond::Exists(Box::new(self))
    }

    /// Its SQL for `dialect`, with its parameters.
    pub fn render(&self, dialect: &dyn Dialect) -> Result<Sql, Error> {
        render::render(self, dialect)
    }

    /// Renders the query for the default dialect.
    #[cfg(feature = "postgres")]
    pub fn to_sql(&self) -> Result<Sql, Error> {
        self.render(&crate::DefaultDialect::default())
    }
}
