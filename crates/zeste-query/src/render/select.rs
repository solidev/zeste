//! `Renderer::select`: a [`Select`] into `SELECT … FROM … WHERE …`, one
//! function per clause.
//!
//! The order matters: the CTEs and the source are written first, in
//! scopes of their own; the query's scope is then opened, and every clause
//! that holds a path (the columns, the conditions, the grouping, the
//! order) registers the joins it needs in it; only then are the joins
//! known, and written after `FROM`.

use std::collections::{BTreeMap, BTreeSet};

use super::{Mode, Renderer, Scope, desugar, lost_scope, mark_required};
use crate::error::Error;
use crate::expr::{Cond, Expr, Op, PathRef};
use crate::meta::HopKind;
use crate::query::{CteBody, ExplicitJoin, Select, Source};

impl Renderer<'_> {
    pub(super) fn select(&mut self, sel: &Select, mode: Mode, sep: &str) -> Result<String, Error> {
        if mode != Mode::Exists
            && let Some(split) = sel.split()
        {
            return self.select(&split, mode, sep);
        }
        let (with, recursive) = self.with(sel)?;
        let depth = self.scopes.len();
        let (alias, root, from) = self.from(sel, depth)?;
        let mut roots = self.roots();
        roots.push(root);
        let filter = desugar(Cond::And(sel.filters.clone()), &roots)?;
        let mut scope = Scope {
            alias: alias.clone(),
            root,
            depth,
            required: BTreeSet::new(),
            joins: BTreeMap::new(),
            grouped: Vec::new(),
            extras: sel.extras.clone(),
        };
        mark_required(&filter, &mut scope);
        for join in &sel.joins {
            mark_required(&join.on, &mut scope);
        }
        self.scopes.push(scope);

        let columns = self.columns(sel, mode, &alias)?;
        let explicit = self.explicit_joins(sel)?;
        let where_ = match &filter {
            Cond::And(parts) if parts.is_empty() => None,
            cond => Some(self.cond(cond, true)?),
        };
        let (group_by, having) = self.grouping(sel, mode)?;
        let (distinct, order) = self.distinct_on(sel, mode)?;

        // The clauses are rendered: all joins are known, including those
        // requested by correlated subqueries.
        let scope = self.scopes.pop().ok_or_else(lost_scope)?;
        let mut clauses = Vec::new();
        if !with.is_empty() {
            let kw = if recursive { "WITH RECURSIVE" } else { "WITH" };
            clauses.push(format!("{kw} {}", with.join(", ")));
        }
        clauses.push(format!("SELECT {distinct}{columns}"));
        clauses.push(format!("FROM {from}"));
        self.joins(&scope, &mut clauses);
        clauses.extend(explicit);
        self.grouped_joins(&scope, &mut clauses)?;
        if let Some(w) = where_ {
            clauses.push(format!("WHERE {w}"));
        }
        if !group_by.is_empty() {
            clauses.push(format!("GROUP BY {}", group_by.join(", ")));
        }
        if let Some(h) = having {
            clauses.push(format!("HAVING {h}"));
        }
        if !order.is_empty() {
            clauses.push(format!("ORDER BY {}", order.join(", ")));
        }
        if let Some(n) = sel.limit {
            clauses.push(format!("LIMIT {n}"));
        }
        if let Some(n) = sel.offset {
            clauses.push(format!("OFFSET {n}"));
        }
        if let Some(lock) = &sel.lock {
            // Only the base table: an outer-joined row cannot be locked.
            clauses.push(lock.sql(&self.q(&alias)));
        }
        Ok(clauses.join(sep))
    }

    /// Another query, in a scope of its own: it does not see the one being
    /// written (a CTE, a branch of a union, a derived table).
    fn apart(&mut self, sel: &Select, mode: Mode) -> Result<String, Error> {
        let saved = std::mem::take(&mut self.scopes);
        let body = self.select(sel, mode, " ")?;
        self.scopes = saved;
        Ok(body)
    }

    /// The CTEs (`name(columns) AS (…)`), and whether one is recursive.
    fn with(&mut self, sel: &Select) -> Result<(Vec<String>, bool), Error> {
        // CTEs do not see the query that declares them: isolated scopes.
        let mut with = Vec::new();
        let mut recursive = false;
        for cte in &sel.ctes {
            let body = match &cte.body {
                CteBody::Plain(s) => self.apart(s, Mode::Rows)?,
                CteBody::Recursive { base, step } => {
                    recursive = true;
                    let base = self.apart(base, Mode::Rows)?;
                    let step = self.apart(step, Mode::Rows)?;
                    format!("{base} UNION ALL {step}")
                }
            };
            let columns = if cte.columns.is_empty() {
                String::new()
            } else {
                let cols: Vec<String> = cte.columns.iter().map(|c| self.q(c)).collect();
                format!("({})", cols.join(", "))
            };
            with.push(format!("{}{} AS ({})", self.q(&cte.name), columns, body));
        }
        if let Source::Found(found) = &sel.source {
            // It sees the CTEs above, and what the query sees outside it.
            let body = self.select(&found.select, Mode::Stored, " ")?;
            let name = self.q(&found_name(sel));
            with.push(format!("{name} AS MATERIALIZED ({body})"));
        }
        Ok((with, recursive))
    }

    /// What follows `FROM`: (the alias the query reads it under, its base
    /// table, empty for a CTE or united rows; the text).
    fn from(
        &mut self,
        sel: &Select,
        depth: usize,
    ) -> Result<(String, &'static str, String), Error> {
        Ok(match &sel.source {
            Source::Table(table) => {
                let alias = format!("t{depth}");
                let from = format!("{} AS {}", self.q(table), self.q(&alias));
                (alias, *table, from)
            }
            Source::Cte { name, alias: None } => (name.clone(), "", self.q(name)),
            Source::Cte {
                name,
                alias: Some(alias),
            } => {
                let from = format!("{} AS {}", self.q(name), self.q(alias));
                (alias.clone(), "", from)
            }
            Source::Union { table, parts, all } => {
                let alias = format!("t{depth}");
                let from = format!("({}) AS {}", self.union(parts, *all)?, self.q(&alias));
                (alias, *table, from)
            }
            Source::Rows { parts, names } => self.united(parts, *names)?,
            Source::Derived { select, alias } => {
                let body = self.apart(select, Mode::Rows)?;
                let from = format!("({body}) AS {}", self.q(alias));
                (alias.clone(), "", from)
            }
            Source::Found(found) => {
                let alias = format!("t{depth}");
                let from = format!("{} AS {}", self.q(&found_name(sel)), self.q(&alias));
                (alias, found.table, from)
            }
        })
    }

    /// The branches of a union of one model's rows, each its columns as
    /// stored and the same extra values.
    fn union(&mut self, parts: &[Select], all: bool) -> Result<String, Error> {
        let names = |part: &Select| -> Vec<String> {
            part.extras.iter().map(|(name, _)| name.clone()).collect()
        };
        let mut bodies = Vec::new();
        for part in parts {
            if !part.columns.is_empty() || !part.group_by.is_empty() {
                return Err(Error::Unsupported(
                    "the branches of a union read the model's columns: one of them \
                     selects its own or is grouped"
                        .to_owned(),
                ));
            }
            if names(part) != names(&parts[0]) {
                return Err(Error::Unsupported(format!(
                    "the branches of a union have the same extra values, in the same \
                     order: {:?} and {:?}",
                    names(&parts[0]),
                    names(part)
                )));
            }
            // A branch does not see the query that reads the union.
            let body = self.apart(part, Mode::Stored)?;
            bodies.push(format!("({body})"));
        }
        let keyword = if all { " UNION ALL " } else { " UNION " };
        Ok(bodies.join(keyword))
    }

    /// Queries that select the same columns, united: `((a) UNION (b)) AS
    /// united(names…)`.
    fn united(
        &mut self,
        parts: &[(Select, bool)],
        names: Option<&'static [&'static str]>,
    ) -> Result<(String, &'static str, String), Error> {
        let mut body = String::new();
        for (i, (part, all)) in parts.iter().enumerate() {
            if i > 0 {
                body.push_str(if *all { " UNION ALL " } else { " UNION " });
            }
            // A branch does not see the query that reads the union.
            let text = self.apart(part, Mode::Rows)?;
            body.push('(');
            body.push_str(&text);
            body.push(')');
        }
        let alias = "united".to_owned();
        let columns = match names {
            Some(names) => format!(
                "({})",
                names
                    .iter()
                    .map(|n| self.q(n))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            None => String::new(),
        };
        let from = format!("({body}) AS {}{columns}", self.q(&alias));
        Ok((alias, "", from))
    }

    /// The columns: `1` under `EXISTS`, the model's (each read as the model
    /// reads it, but in a union's branch) and its extra values, or those
    /// the query selected.
    fn columns(&mut self, sel: &Select, mode: Mode, alias: &str) -> Result<String, Error> {
        if mode == Mode::Exists {
            return Ok("1".to_owned());
        }
        if !sel.columns.is_empty() {
            let mut cols = Vec::new();
            for item in &sel.columns {
                let expr = self.expr(&item.expr)?;
                cols.push(match &item.alias {
                    Some(a) => format!("{expr} AS {}", self.q(a)),
                    None => expr,
                });
            }
            return Ok(cols.join(", "));
        }
        if sel.default_columns.is_empty() {
            return Err(Error::Unsupported(format!(
                "the query on {alias} selects no column"
            )));
        }
        let mut cols: Vec<String> = sel
            .default_columns
            .iter()
            .map(|c| {
                let stored = format!("{}.{}", self.q(alias), self.q(c));
                match sel.default_reads.iter().find(|(name, _)| name == c) {
                    Some((_, template)) if mode != Mode::Stored => {
                        format!("{} AS {}", template.replace("{}", &stored), self.q(c))
                    }
                    _ => stored,
                }
            })
            .collect();
        for (name, _) in &sel.extras {
            let value = self.expr(&Expr::Extra(name.clone()))?;
            cols.push(format!("{value} AS {}", self.q(name)));
        }
        Ok(cols.join(", "))
    }

    /// The joins written by hand (to a CTE, a link table).
    fn explicit_joins(&mut self, sel: &Select) -> Result<Vec<String>, Error> {
        let mut explicit = Vec::new();
        for ExplicitJoin { table, alias, on } in &sel.joins {
            let on = self.cond(on, true)?;
            let target = if table == alias {
                self.q(table)
            } else {
                format!("{} AS {}", self.q(table), self.q(alias))
            };
            explicit.push(format!("INNER JOIN {target} ON {on}"));
        }
        Ok(explicit)
    }

    /// The joins the paths registered, `INNER` where a filter requires them.
    fn joins(&self, scope: &Scope, clauses: &mut Vec<String>) {
        // Key order always puts a prefix before its extensions.
        for (alias, join) in &scope.joins {
            let kw = if join.inner {
                "INNER JOIN"
            } else {
                "LEFT JOIN"
            };
            clauses.push(format!(
                "{kw} {} AS {} ON {}.{} = {}.{}",
                self.q(join.hop.to_table),
                self.q(alias),
                self.q(alias),
                self.q(join.hop.to_col),
                self.q(&join.parent),
                self.q(join.hop.from_col),
            ));
        }
    }

    /// The grouped aggregates over a relation: each a derived table, its
    /// own query that does not see this one, joined by the relation's key.
    fn grouped_joins(&mut self, scope: &Scope, clauses: &mut Vec<String>) -> Result<(), Error> {
        for grouped in &scope.grouped {
            let key = Expr::Col(PathRef {
                root: grouped.hop.to_table,
                hops: Vec::new(),
                col: grouped.hop.to_col,
            });
            let mut sub = Select::from_source(Source::Table(grouped.hop.to_table), &[]);
            // Through a link table, the groups are the link's origins.
            let key = match grouped.hop.kind {
                HopKind::M2m {
                    through,
                    through_from,
                    through_to,
                } => {
                    let link = format!("{}_through", grouped.hop.name);
                    let column = |col: &str| Expr::Alias {
                        alias: link.clone(),
                        col: col.to_owned(),
                    };
                    sub.joins.push(ExplicitJoin {
                        table: through.to_owned(),
                        alias: link.clone(),
                        on: Cond::Cmp(column(through_to), Op::Eq, key),
                    });
                    column(through_from)
                }
                _ => key,
            };
            sub.filters.extend(grouped.filter.clone());
            sub.columns = vec![crate::path::SelectItem {
                expr: key.clone(),
                alias: Some("k".to_owned()),
            }];
            for (i, (_, value)) in grouped.values.iter().enumerate() {
                sub.columns.push(crate::path::SelectItem {
                    expr: value.clone(),
                    alias: Some(format!("v{i}")),
                });
            }
            sub.group_by = vec![key];
            let body = self.apart(&sub, Mode::Rows)?;
            clauses.push(format!(
                "LEFT JOIN ({body}) AS {} ON {}.{} = {}.{}",
                self.q(&grouped.alias),
                self.q(&grouped.alias),
                self.q("k"),
                self.q(&grouped.parent),
                self.q(grouped.hop.from_col),
            ));
        }
        Ok(())
    }
}

/// The name of the CTE that holds the rows found: `found`, unless a CTE of
/// the query has it.
fn found_name(sel: &Select) -> String {
    let mut name = "found".to_owned();
    while sel.ctes.iter().any(|cte| cte.name == name) {
        name.push('_');
    }
    name
}
