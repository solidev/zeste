//! Before rendering, conditions through a multi-valued relation are
//! rewritten (`desugar`): the part under the relation is lifted into an
//! `EXISTS` on the related rows, so that a filter never duplicates rows.

use super::aggregate::exists_for;
use crate::error::Error;
use crate::expr::{Cond, Expr, PathRef};
use crate::meta::Hop;

/// Rewrites `any(..)` and filters on multi-valued paths into `EXISTS`.
/// `roots` are the tables of the queries it may read: those around, then
/// the condition's own.
pub(super) fn desugar(cond: Cond, roots: &[&'static str]) -> Result<Cond, Error> {
    let each = |parts: Vec<Cond>| -> Result<Vec<Cond>, Error> {
        parts.into_iter().map(|c| desugar(c, roots)).collect()
    };
    Ok(match cond {
        Cond::And(parts) => Cond::And(each(parts)?),
        Cond::Or(parts) => Cond::Or(each(parts)?),
        Cond::Not(inner) => Cond::Not(Box::new(desugar(*inner, roots)?)),
        Cond::NotTrue(inner) => Cond::NotTrue(Box::new(desugar(*inner, roots)?)),
        Cond::Any {
            root: any_root,
            hops,
            inner,
        } => {
            if !roots.contains(&any_root) {
                return Err(Error::RootMismatch {
                    column: hops.iter().map(|h| h.name).collect::<Vec<_>>().join("__"),
                    path_root: any_root,
                    scope_root: roots.last().copied().unwrap_or_default().to_owned(),
                });
            }
            exists_for(any_root, &hops, *inner)?
        }
        leaf @ (Cond::Cmp(..)
        | Cond::In(..)
        | Cond::InSub(..)
        | Cond::IsNull(..)
        | Cond::Similar { .. }) => match lift(leaf)? {
            any @ Cond::Any { .. } => desugar(any, roots)?,
            same => same,
        },
        other => other,
    })
}

/// If a leaf compares a column reached through a multi-valued hop, turns
/// it into an `any` on that hop. The other columns of the leaf become
/// references to the enclosing query.
fn lift(leaf: Cond) -> Result<Cond, Error> {
    let mut found: Option<(&'static str, Vec<&'static Hop>)> = None;
    visit_exprs(&leaf, &mut |e| {
        if let Expr::Col(p) = e
            && found.is_none()
            && let Some(k) = p.hops.iter().position(|h| h.multi())
        {
            found = Some((p.root, p.hops[..=k].to_vec()));
        }
    });
    let Some((root, prefix)) = found else {
        return Ok(leaf);
    };
    let target = prefix[prefix.len() - 1];
    if matches!(leaf, Cond::IsNull(..)) {
        return Err(Error::Unsupported(format!(
            "IS NULL through the multi-valued relation `{}` is ambiguous; write \
             `any(..)` or `!any(..)`",
            target.name
        )));
    }
    let rebase = |e: Expr| -> Result<Expr, Error> {
        match e {
            Expr::Col(p) if p.root == root && starts_with(&p.hops, &prefix) => {
                Ok(Expr::Col(PathRef {
                    root: target.to_table,
                    hops: p.hops[prefix.len()..].to_vec(),
                    col: p.col,
                }))
            }
            Expr::Col(p) => Ok(Expr::Outer(p)),
            Expr::Outer(p) => Err(Error::Unsupported(format!(
                "`{}.outer()` in a filter through the multi-valued relation `{}`: \
                 write the filter with `any(..)` to resolve the scope ambiguity",
                p.dotted(),
                target.name
            ))),
            other => Ok(other),
        }
    };
    let inner = map_exprs(leaf, &rebase)?;
    Ok(Cond::Any {
        root,
        hops: prefix,
        inner: Box::new(inner),
    })
}

fn starts_with(hops: &[&'static Hop], prefix: &[&'static Hop]) -> bool {
    hops.len() >= prefix.len() && hops.iter().zip(prefix).all(|(a, b)| std::ptr::eq(*a, *b))
}

/// Walks the expressions of a leaf, function arguments included, without
/// entering subqueries.
fn visit_exprs(leaf: &Cond, f: &mut dyn FnMut(&Expr)) {
    fn walk(e: &Expr, f: &mut dyn FnMut(&Expr)) {
        f(e);
        match e {
            Expr::Func(_, args) => {
                for a in args {
                    walk(a, f);
                }
            }
            Expr::Infix(left, _, right) => {
                walk(left, f);
                walk(right, f);
            }
            Expr::Json { base, steps, .. } => {
                walk(base, f);
                for step in steps {
                    walk(step, f);
                }
            }
            Expr::OrderedAgg(_, arg, others) => {
                walk(arg, f);
                others.iter().for_each(|o| walk(o, f));
            }
            Expr::Wrapped(_, arg) | Expr::Cast(arg, _) => walk(arg, f),
            _ => {}
        }
    }
    match leaf {
        Cond::Cmp(a, _, b) => {
            walk(a, f);
            walk(b, f);
        }
        Cond::In(e, values) => {
            walk(e, f);
            for v in values {
                walk(v, f);
            }
        }
        Cond::Similar { text, to, .. } => {
            walk(text, f);
            walk(to, f);
        }
        Cond::InSub(e, _) | Cond::IsNull(e, _) => walk(e, f),
        _ => {}
    }
}

fn map_exprs(leaf: Cond, f: &dyn Fn(Expr) -> Result<Expr, Error>) -> Result<Cond, Error> {
    fn walk(e: Expr, f: &dyn Fn(Expr) -> Result<Expr, Error>) -> Result<Expr, Error> {
        match e {
            Expr::Func(name, args) => {
                let args: Result<Vec<Expr>, Error> = args.into_iter().map(|a| walk(a, f)).collect();
                Ok(Expr::Func(name, args?))
            }
            Expr::Infix(left, op, right) => Ok(Expr::Infix(
                Box::new(walk(*left, f)?),
                op,
                Box::new(walk(*right, f)?),
            )),
            Expr::Json { base, steps, text } => {
                let steps: Result<Vec<Expr>, Error> =
                    steps.into_iter().map(|s| walk(s, f)).collect();
                Ok(Expr::Json {
                    base: Box::new(walk(*base, f)?),
                    steps: steps?,
                    text,
                })
            }
            Expr::OrderedAgg(name, arg, others) => {
                let others: Result<Vec<Expr>, Error> =
                    others.into_iter().map(|o| walk(o, f)).collect();
                Ok(Expr::OrderedAgg(name, Box::new(walk(*arg, f)?), others?))
            }
            Expr::Wrapped(template, arg) => Ok(Expr::Wrapped(template, Box::new(walk(*arg, f)?))),
            Expr::Cast(arg, sql_type) => Ok(Expr::Cast(Box::new(walk(*arg, f)?), sql_type)),
            other => f(other),
        }
    }
    Ok(match leaf {
        Cond::Cmp(a, op, b) => Cond::Cmp(walk(a, f)?, op, walk(b, f)?),
        Cond::In(e, values) => {
            let values: Result<Vec<Expr>, Error> = values.into_iter().map(|v| walk(v, f)).collect();
            Cond::In(walk(e, f)?, values?)
        }
        Cond::InSub(e, sub) => Cond::InSub(walk(e, f)?, sub),
        Cond::IsNull(e, n) => Cond::IsNull(walk(e, f)?, n),
        Cond::Similar {
            text,
            to,
            threshold,
        } => Cond::Similar {
            text: walk(text, f)?,
            to: walk(to, f)?,
            threshold,
        },
        other => other,
    })
}
