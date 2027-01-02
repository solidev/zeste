//! The resolver: from a `Select` to SQL.
//!
//! Three rules do most of the work.
//!
//! 1. **Joins inferred from paths.** Each path prefix becomes a join whose
//!    alias is the concatenation of the hops; two paths that share a prefix
//!    share the join.
//! 2. **`LEFT` by default, `INNER` only when it is safe**: non-null foreign
//!    key, or path required by a filter that rejects NULL in conjunctive
//!    position (never under `OR` or `NOT`).
//! 3. **A filter through a multi-valued relation becomes `EXISTS`**, with no
//!    join and therefore no duplicates. `any(..)` groups several conditions
//!    on the same related row.
//!
//! Each subquery opens a scope. Aliases are `t<depth>` for the base table
//! and, under the root, prefixed with that alias.
//!
//! [`render`] is here, with the types a rendering holds (`Renderer`,
//! `Scope`, `Join`, `Grouped`); the rest by concern: `select.rs` (a
//! query, clause by clause), `scope.rs` (registering a path's joins),
//! `expr.rs` (conditions and expressions), `case.rs` (`CASE`, `FILTER`),
//! `grouping.rs` (`GROUP BY`,
//! `HAVING`, `ORDER BY`), `aggregate.rs` (aggregates over a relation, `EXISTS`),
//! `desugar.rs` (conditions through a relation to many, rewritten first),
//! `write.rs` (`UPDATE`, `INSERT`, `DELETE`), `quoted.rs` (a text, a zone in
//! the SQL).

mod aggregate;
mod case;
mod conflict;
mod desugar;
mod distinct;
mod expr;
mod grouping;
mod many;
mod quoted;
mod scope;
mod select;
mod write;

pub use expr::LONG_IN;
pub(crate) use many::{render_insert_many, render_update_many};
pub(crate) use write::{Returned, Written, render_delete, render_insert, render_update};

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::dialect::Dialect;
use crate::error::Error;
use crate::expr::{Cond, Expr};
use crate::meta::Hop;
use crate::query::Select;
use crate::value::Value;
use desugar::desugar;
use scope::mark_required;

/// A rendered query: text and parameters, in the order of their numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Sql {
    /// The SQL text, `$1`… for the parameters.
    pub text: String,
    /// The parameters, in the order of their numbers.
    pub params: Vec<Value>,
    /// The server's settings it runs under, name and value, local to its
    /// transaction (`SET LOCAL`): a vector index's scan, the threshold of
    /// [`similar_to`](crate::Path::similar_to). `Db` sends them; a text run
    /// by hand needs them too.
    pub settings: Vec<(&'static str, String)>,
}

impl fmt::Display for Sql {
    /// The text, followed by the parameters: the form frozen by snapshot tests.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)?;
        if !self.params.is_empty() {
            write!(f, "\n-- {:?}", self.params)?;
        }
        for (name, value) in &self.settings {
            write!(f, "\n-- SET LOCAL {name} = '{value}'")?;
        }
        Ok(())
    }
}

/// The SQL of a query for `dialect`: the text, `\n` between its clauses,
/// and its parameters in order.
pub fn render(select: &Select, dialect: &dyn Dialect) -> Result<Sql, Error> {
    let mut r = Renderer::new(dialect);
    r.settings.extend(select.settings().iter().cloned());
    let text = r.select(select, Mode::Rows, "\n")?;
    Ok(r.into_sql(text))
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Rows,
    /// A branch of a union: the model's columns as they are stored. The
    /// query that reads the union applies the columns' own readings.
    Stored,
    /// Under `EXISTS`: the column list does not matter.
    Exists,
}

struct Join {
    hop: &'static Hop,
    parent: String,
    inner: bool,
}

struct Scope {
    alias: String,
    /// Base table; empty when the source is a CTE.
    root: &'static str,
    depth: usize,
    /// Aliases of the joins required by a conjunctive filter.
    required: BTreeSet<String>,
    /// Joins registered on demand, while rendering the clauses.
    joins: BTreeMap<String, Join>,
    /// Grouped aggregates over a relation, each a derived table joined
    /// once: registered on demand too.
    grouped: Vec<Grouped>,
    /// The extra values of the query: its own expression, or `None` for a
    /// value that comes from the source.
    extras: Vec<(String, Option<Expr>)>,
}

/// `LEFT JOIN (SELECT fk, agg… FROM related WHERE filter GROUP BY fk)`.
struct Grouped {
    /// What tells two of them apart: the relation and the filter.
    key: String,
    alias: String,
    hop: &'static Hop,
    /// The alias of the table the relation starts from: the query's own,
    /// or the join of the foreign keys that lead to it.
    parent: String,
    filter: Option<Cond>,
    /// The aggregates, as `v0`, `v1`…, each with what tells it apart.
    values: Vec<(String, Expr)>,
}

struct Renderer<'d> {
    d: &'d dyn Dialect,
    params: Vec<Value>,
    scopes: Vec<Scope>,
    /// What the statement runs under ([`Sql::settings`]).
    settings: Vec<(&'static str, String)>,
    /// The lowest threshold of its `similar_to`s, which is one of them.
    similar: Option<f32>,
}

impl<'d> Renderer<'d> {
    fn new(d: &'d dyn Dialect) -> Self {
        Renderer {
            d,
            params: Vec::new(),
            scopes: Vec::new(),
            settings: Vec::new(),
            similar: None,
        }
    }

    /// The statement rendered: its text, with what it was given.
    fn into_sql(mut self, text: String) -> Sql {
        // The exact value of the `real` PostgreSQL compares with.
        let similar = self.similar.map(|t| f64::from(t).to_string());
        self.settings
            .extend(similar.map(|t| ("pg_trgm.similarity_threshold", t)));
        Sql {
            text,
            params: self.params,
            settings: self.settings,
        }
    }

    fn q(&self, ident: &str) -> String {
        self.d.quote(ident)
    }
}

/// The stack of scopes is empty where zeste's own code opened one: never,
/// unless the renderer is wrong. An error then, not a panic.
fn lost_scope() -> Error {
    Error::Unsupported(
        "the renderer lost the scope of the query it was writing: a bug of zeste, to report"
            .to_owned(),
    )
}
