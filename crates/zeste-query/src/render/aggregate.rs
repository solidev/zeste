//! Aggregates over a relation: one grouped derived table joined once per
//! relation and filter (`grouped_aggregate`), or a correlated subquery
//! (`related_select`), and the `EXISTS` a filter through a multi-valued
//! relation becomes.

use super::{Grouped, Mode, Renderer, Scope};
use crate::error::Error;
use crate::expr::{Cond, Expr, Op, PathRef};
use crate::meta::{Hop, HopKind};
use crate::query::{ExplicitJoin, Select, Source};

impl Renderer<'_> {
    /// An aggregate as a correlated subquery: computed once for each row
    /// of the query, over the rows its relation reaches.
    pub(super) fn aggregate(
        &mut self,
        func: &'static str,
        root: &'static str,
        hops: &[&'static Hop],
        arg: &Option<Box<Expr>>,
        filter: &Option<Box<Cond>>,
        cast: Option<&'static str>,
    ) -> Result<String, Error> {
        let scope_root = self.scopes.last().map_or("", |s| s.root);
        if root != scope_root {
            return Err(Error::RootMismatch {
                column: hops.iter().map(|h| h.name).collect::<Vec<_>>().join("__"),
                path_root: root,
                scope_root: scope_root.to_owned(),
            });
        }
        let (mut counted, tail) = related_select(root, hops)?;
        if tail.is_some() {
            return Err(Error::Unsupported(
                "an aggregate is over the rows of the first multi-valued relation of \
                 its path: nothing can follow it"
                    .to_owned(),
            ));
        }
        if let Some(filter) = filter {
            counted.filters.push((**filter).clone());
        }
        let argument = match arg {
            Some(arg) => (**arg).clone(),
            None => Expr::Raw("*"),
        };
        counted.columns = vec![crate::path::SelectItem {
            expr: Expr::Func(func, vec![argument]),
            alias: None,
        }];
        let sub = format!("({})", self.select(&counted, Mode::Rows, " ")?);
        Ok(match cast {
            Some(sql_type) => format!("CAST({sub} AS {sql_type})"),
            None => sub,
        })
    }

    /// An aggregate computed for every row at once: registers a grouped
    /// derived table on the current query (or finds the one the same
    /// relation and filter already have) and reads its value from it.
    pub(super) fn grouped_aggregate(
        &mut self,
        func: &'static str,
        root: &'static str,
        hops: &[&'static Hop],
        arg: &Option<Box<Expr>>,
        filter: &Option<Box<Cond>>,
        cast: Option<&'static str>,
    ) -> Result<String, Error> {
        let relation = hops.iter().map(|h| h.name).collect::<Vec<_>>().join("__");
        let (hop, before) = grouped_hop(hops, &relation)?;
        let Some(scope) = self.scopes.last_mut() else {
            return Err(Error::Unsupported(
                "a grouped aggregate needs a query to join to".to_owned(),
            ));
        };
        if root != scope.root {
            return Err(Error::RootMismatch {
                column: relation,
                path_root: root,
                scope_root: scope.root.to_owned(),
            });
        }
        let parent = scope.register(&PathRef {
            root,
            hops: before.to_vec(),
            col: hop.from_col,
        })?;
        let index = scope.group(format!("{relation}:{filter:?}"), hop, parent, filter);
        let group = &mut scope.grouped[index];
        let argument = match arg {
            Some(arg) => (**arg).clone(),
            None => Expr::Raw("*"),
        };
        let column = group.value(func, argument);
        let alias = group.alias.clone();
        let value = format!("{}.{}", self.q(&alias), self.q(&format!("v{column}")));
        // A row without related rows has no group: its count is 0.
        let value = if func == "COUNT" {
            format!("COALESCE({value}, 0)")
        } else {
            value
        };
        Ok(match cast {
            Some(sql_type) => format!("CAST({value} AS {sql_type})"),
            None => value,
        })
    }
}

/// The relation a grouped aggregate is over: its last hop, a relation to
/// many, reached through foreign keys (the hops before it).
fn grouped_hop<'h>(
    hops: &'h [&'static Hop],
    relation: &str,
) -> Result<(&'static Hop, &'h [&'static Hop]), Error> {
    // Foreign keys, then the relation whose rows are aggregated.
    match hops.split_last() {
        Some((hop, before)) if hop.multi() && before.iter().all(|h| !h.multi()) => {
            Ok((*hop, before))
        }
        _ => Err(Error::Unsupported(format!(
            "a grouped aggregate is over the rows of one multi-valued relation, \
             reached from the model queried or through foreign keys: `{relation}` \
             is not (use the aggregate without `grouped()`)"
        ))),
    }
}

impl Scope {
    /// The grouped derived table of this relation and filter: the one
    /// already registered, or a new one. Its index in `grouped`.
    fn group(
        &mut self,
        key: String,
        hop: &'static Hop,
        parent: String,
        filter: &Option<Box<Cond>>,
    ) -> usize {
        if let Some(index) = self.grouped.iter().position(|g| g.key == key) {
            return index;
        }
        let n = self.grouped.len();
        let alias = if self.depth == 0 {
            format!("{}_g{n}", hop.name)
        } else {
            format!("{}__{}_g{n}", self.alias, hop.name)
        };
        self.grouped.push(Grouped {
            key,
            alias,
            hop,
            parent,
            filter: filter.as_deref().cloned(),
            values: Vec::new(),
        });
        n
    }
}

impl Grouped {
    /// The column (`v0`, `v1`…) of `func(argument)` in the derived table:
    /// the one already asked for, or a new one.
    fn value(&mut self, func: &'static str, argument: Expr) -> usize {
        let value_key = format!("{func}:{argument:?}");
        match self.values.iter().position(|(k, _)| *k == value_key) {
            Some(column) => column,
            None => {
                self.values
                    .push((value_key, Expr::Func(func, vec![argument])));
                self.values.len() - 1
            }
        }
    }
}

/// `EXISTS` on the target of the first multi-valued hop of `hops`. The hops
/// before it are joined in the enclosing query, those after it become a
/// nested `any`.
pub(super) fn exists_for(
    root: &'static str,
    hops: &[&'static Hop],
    inner: Cond,
) -> Result<Cond, Error> {
    let (mut sub, tail) = related_select(root, hops)?;
    sub.filters.push(match tail {
        Some((tail_root, tail_hops)) => Cond::Any {
            root: tail_root,
            hops: tail_hops,
            inner: Box::new(inner),
        },
        None => inner,
    });
    Ok(Cond::Exists(Box::new(sub)))
}

/// The rows related to the current row of the enclosing query by `hops`, up
/// to and including the first multi-valued hop: a sub-query on that hop's
/// target, correlated to the enclosing query. Returns it with the hops left
/// after it, if any, and the table they start from.
#[allow(clippy::type_complexity)]
pub(super) fn related_select(
    root: &'static str,
    hops: &[&'static Hop],
) -> Result<(Select, Option<(&'static str, Vec<&'static Hop>)>), Error> {
    if hops.is_empty() {
        return Err(Error::Unsupported(
            "a relation is needed here: the path has none".to_owned(),
        ));
    }
    let k = hops
        .iter()
        .position(|h| h.multi())
        .unwrap_or(hops.len() - 1);
    let target = hops[k];
    let tail = (k + 1 < hops.len()).then(|| (target.to_table, hops[k + 1..].to_vec()));
    let outer_key = Expr::Outer(PathRef {
        root,
        hops: hops[..k].to_vec(),
        col: target.from_col,
    });
    let target_key = Expr::Col(PathRef {
        root: target.to_table,
        hops: Vec::new(),
        col: target.to_col,
    });

    let mut sub = Select::from_source(Source::Table(target.to_table), &[]);
    match target.kind {
        HopKind::M2m {
            through,
            through_from,
            through_to,
        } => {
            let alias = format!("{}_through", target.name);
            let link = |col: &str| Expr::Alias {
                alias: alias.clone(),
                col: col.to_owned(),
            };
            sub.joins.push(ExplicitJoin {
                table: through.to_owned(),
                alias: alias.clone(),
                on: Cond::Cmp(link(through_to), Op::Eq, target_key),
            });
            sub.filters
                .push(Cond::Cmp(link(through_from), Op::Eq, outer_key));
        }
        HopKind::Fk { .. } | HopKind::Reverse => {
            sub.filters.push(Cond::Cmp(target_key, Op::Eq, outer_key));
        }
    }
    Ok((sub, tail))
}
