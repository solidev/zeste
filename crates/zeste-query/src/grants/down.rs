//! Grants that walk down a tree: a grant on a node reaches every node below
//! it; a node whose cut column is true takes nothing from above, except the
//! grants whose level passes the cuts (`keeps`). What
//! `grants(.., down(cut = restricted, keeps = [..]))` declares ([`Down`]).
//!
//! The condition is a union of tree walks ([`Subtree`]), each from the
//! nodes where the user holds a grant that gives the level asked:
//!
//! - one walk from those grants, which does not enter a cut node
//!   (`stop_at(cut)`);
//! - one walk from the grants whose level passes the cuts, which enters
//!   every node.
//!
//! A starting node is reached even when it is cut itself: its own grants
//! apply inside. An inheritance from a parent model (`inherits(..)`)
//! starts the walks at the tree's roots that point to a granted parent, a
//! cut root taking nothing from it unless the level passes.

use super::levels::Levels;
use super::table::{Grantee, GrantsTable, Inherit, stored};
use super::table::{Grants, HasGrants};
use crate::expr::{Cond, Expr, PathRef};
use crate::key::Keyed;
use crate::path::{NotNull, Path};
use crate::query::Select;
use crate::tree::Subtree;

/// How the target's tree is walked: what `down(..)` declares.
#[derive(Debug, Clone, Copy)]
pub struct Down {
    /// The target's column that holds a node's parent (its tree).
    pub parent: &'static str,
    /// The target's boolean column that cuts a node from above, if any.
    pub cut: Option<&'static str>,
    /// The stored values of the levels that pass the cuts (`keeps`, and
    /// the levels that bring one of them).
    pub keeps: fn() -> Vec<String>,
}

/// A column of the target.
fn col<M: Keyed>(col: &'static str) -> Expr {
    Expr::Col(PathRef {
        root: M::TABLE,
        hops: Vec::new(),
        col,
    })
}

/// The stored values in both lists.
fn both(a: &[String], b: &[String]) -> Vec<String> {
    a.iter().filter(|v| b.contains(v)).cloned().collect()
}

impl Down {
    /// A node cut from above: the cut column true.
    fn cut<M: Keyed>(&self) -> Option<Cond> {
        self.cut.map(|c| {
            Cond::Cmp(
                col::<M>(c),
                crate::expr::Op::Eq,
                Expr::Lit(crate::value::Value::Bool(true)),
            )
        })
    }

    /// The nodes below (and with) the nodes `start` keeps: through the cuts
    /// when `passes`, stopping at them otherwise.
    fn walk<M: Keyed>(&self, start: Cond, passes: bool) -> Select {
        let walk = Subtree::<M>::new(self.parent, crate::tree::Start::Where(start));
        let walk = match (passes, self.cut::<M>()) {
            (false, Some(cut)) => walk.stop_at(cut),
            _ => walk,
        };
        walk.into()
    }

    /// The nodes the grants of `table` reach, the levels stored in `levels`
    /// giving what is asked: two walks, as the module says.
    fn reached_by_grants<M: Keyed>(
        &self,
        table: &GrantsTable,
        user: &dyn Grantee,
        levels: Vec<String>,
    ) -> Vec<Cond> {
        let passing = both(&levels, &(self.keeps)());
        let mut out = Vec::new();
        if let Some(held) = table.holding(user, levels) {
            let start = Cond::InSub(col::<M>(M::PK), Box::new(held));
            out.push(Cond::InSub(
                col::<M>(M::PK),
                Box::new(self.walk::<M>(start, false)),
            ));
        }
        if self.cut.is_some()
            && let Some(held) = table.holding(user, passing)
        {
            let start = Cond::InSub(col::<M>(M::PK), Box::new(held));
            out.push(Cond::InSub(
                col::<M>(M::PK),
                Box::new(self.walk::<M>(start, true)),
            ));
        }
        out
    }

    /// The nodes an inheritance reaches: the roots pointing to a parent
    /// whose grants give the level (a cut root not, unless the level
    /// passes), and below them.
    fn reached_by_parent<M: Keyed, L: Levels>(
        &self,
        inherit: &Inherit<L>,
        user: &dyn Grantee,
        level: L,
    ) -> Vec<Cond> {
        let giving = (inherit.giving)(level);
        let passing = both(&giving, &(self.keeps)());
        let root = Cond::IsNull(col::<M>(self.parent), true);
        let mut out = Vec::new();
        let mut walk_from = |levels: Vec<String>, passes: bool| {
            let Some(held) = inherit.parent.holding(user, levels) else {
                return;
            };
            let mut start = vec![
                root.clone(),
                Cond::InSub(col::<M>(inherit.by), Box::new(held)),
            ];
            if let (false, Some(cut)) = (passes, self.cut::<M>()) {
                start.push(Cond::NotTrue(Box::new(cut)));
            }
            let walk = self.walk::<M>(Cond::And(start), passes);
            out.push(Cond::InSub(col::<M>(M::PK), Box::new(walk)));
        };
        walk_from(giving, false);
        if self.cut.is_some() {
            walk_from(passing, true);
        }
        out
    }

    /// `granted(user, level)` of a target whose grants walk its tree.
    pub fn granted<M: Keyed, L: Levels>(
        &self,
        own: &GrantsTable,
        inherits: &[Inherit<L>],
        user: &dyn Grantee,
        level: L,
    ) -> Cond {
        let mut any = self.reached_by_grants::<M>(own, user, stored(level.granted_by()));
        for inherit in inherits {
            any.extend(self.reached_by_parent::<M, L>(inherit, user, level));
        }
        match any.is_empty() {
            true => Cond::Const(false),
            false => Cond::Or(any),
        }
    }

    /// `navigable(user)`: the ancestors of the nodes the user holds a level
    /// on (`held`), not held themselves.
    pub fn navigable<M: Keyed>(&self, held: Cond) -> Cond {
        let above =
            crate::tree::Ancestry::<M>::new(self.parent, crate::tree::Start::Where(held.clone()))
                .without_self();
        Cond::And(vec![
            Cond::InSub(col::<M>(M::PK), Box::new(above.into())),
            Cond::NotTrue(Box::new(held)),
        ])
    }
}

/// The cut column of `down(cut = ..)`: a `bool` column of the target, never
/// null.
#[diagnostic::on_unimplemented(
    message = "the cut of `down(..)` is a column of the target of type `bool`",
    label = "not a `bool` column"
)]
pub trait CutColumn {
    /// The column's name.
    fn column(self) -> &'static str;
}

impl CutColumn for Path<bool, NotNull> {
    fn column(self) -> &'static str {
        self.into_path_ref().col
    }
}

/// The nodes where `user` holds any level: the lowest levels (those that
/// bring no other), each granted.
pub fn held_any<M: HasGrants>(user: &impl Grantee) -> Cond {
    type L<M> = <<M as HasGrants>::Grants as Grants>::Level;
    let lowest = L::<M>::ALL
        .iter()
        .filter(|l| l.brings().iter().count() == 1);
    Cond::Or(lowest.map(|l| M::granted(user, *l)).collect())
}

/// `M::navigable(user)`, what `down(..)` writes on the target: the
/// ancestors of the nodes `user` holds a level on, not held themselves.
pub fn navigable<M: HasGrants>(user: &impl Grantee) -> Cond {
    match <M::Grants as Grants>::down() {
        Some(down) => down.navigable::<M>(held_any::<M>(user)),
        None => Cond::Const(false),
    }
}
