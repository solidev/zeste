//! A query's scope while it is rendered (`Scope`, in `render.rs`): the
//! joins its paths ask for, registered by their aliases.
//!
//! Each subquery opens a scope (`Renderer::scopes`); a path registers the
//! joins of its hops there (`Scope::register`), and the `FROM` is written
//! from them once every clause is rendered, so that a join is written once
//! and `INNER` only when a conjunctive filter requires it.

use super::{Join, Renderer, Scope, lost_scope};
use crate::error::Error;
use crate::expr::{Cond, Expr, PathRef};
use crate::meta::Hop;

impl Renderer<'_> {
    /// The query a path from the table `root` is read in: this one when it
    /// is on that table, else the nearest one around it that is, as SQL
    /// finds a name. So a condition written once (`Profile::name().ne("")`)
    /// is the same in a query on its table and in a sub-query of it.
    /// None on that table: this one, which refuses the path.
    pub(super) fn scope_of(&mut self, root: &str) -> Result<&mut Scope, Error> {
        let last = self.scopes.len().checked_sub(1).ok_or_else(lost_scope)?;
        let found = self.scopes.iter().rposition(|scope| scope.root == root);
        Ok(&mut self.scopes[found.unwrap_or(last)])
    }

    /// The tables of the queries open, this one's last.
    pub(super) fn roots(&self) -> Vec<&'static str> {
        self.scopes.iter().map(|scope| scope.root).collect()
    }
}

impl Scope {
    fn join_alias(&self, hops: &[&'static Hop]) -> String {
        if hops.is_empty() {
            return self.alias.clone();
        }
        let names: Vec<&str> = hops.iter().map(|h| h.name).collect();
        let names = names.join("__");
        short_alias(if self.depth == 0 {
            names
        } else {
            format!("{}__{}", self.alias, names)
        })
    }

    fn require(&mut self, path: &PathRef) {
        // A column of a query around this one joins nothing here.
        if path.root != self.root {
            return;
        }
        for k in 1..=path.hops.len() {
            let alias = self.join_alias(&path.hops[..k]);
            self.required.insert(alias);
        }
    }

    /// Registers the joins of the path and returns the alias of its last
    /// table.
    pub(super) fn register(&mut self, path: &PathRef) -> Result<String, Error> {
        if path.root != self.root {
            return Err(Error::RootMismatch {
                column: path.dotted(),
                path_root: path.root,
                scope_root: if self.root.is_empty() {
                    format!("the CTE {}", self.alias)
                } else {
                    self.root.to_owned()
                },
            });
        }
        let mut parent = self.alias.clone();
        let mut parent_inner = true;
        for k in 1..=path.hops.len() {
            let hop = path.hops[k - 1];
            let alias = self.join_alias(&path.hops[..k]);
            if let Some(join) = self.joins.get(&alias) {
                parent_inner = join.inner;
            } else {
                if hop.multi() {
                    return Err(Error::MultiValued { relation: hop.name });
                }
                let inner =
                    parent_inner && (hop.always_present() || self.required.contains(&alias));
                self.joins.insert(
                    alias.clone(),
                    Join {
                        hop,
                        parent: parent.clone(),
                        inner,
                    },
                );
                parent_inner = inner;
            }
            parent = alias;
        }
        Ok(parent)
    }
}

/// PostgreSQL cuts a name at 63 bytes, silently: two long aliases that
/// start alike would then be one. A longer alias keeps its start and
/// ends with a hash of the whole.
fn short_alias(alias: String) -> String {
    const LONGEST: usize = 63;
    if alias.len() <= LONGEST {
        return alias;
    }
    // FNV-1a, as `nested_key`: stable, and not for security.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in alias.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut end = LONGEST - 17;
    while !alias.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}_{hash:016x}", alias.get(..end).unwrap_or_default())
}

/// Marks the joins a filter requires: those of the columns compared
/// directly by a predicate that rejects NULL, in conjunctive position.
pub(super) fn mark_required(cond: &Cond, scope: &mut Scope) {
    let mut direct = |e: &Expr| {
        if let Expr::Col(path) = e {
            scope.require(path);
        }
    };
    match cond {
        Cond::Cmp(a, op, b) if op.null_rejecting() => {
            direct(a);
            direct(b);
        }
        Cond::Similar { text, to, .. } => {
            direct(text);
            direct(to);
        }
        Cond::In(e, _) | Cond::InSub(e, _) | Cond::IsNull(e, false) => direct(e),
        Cond::And(parts) => {
            for p in parts {
                mark_required(p, scope);
            }
        }
        _ => {}
    }
}
