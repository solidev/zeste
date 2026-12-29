//! Tables of grants: who (a user, a group) has which level on which
//! object. [`Grants`] is what `#[model(grants(target = M, levels = L))]`
//! writes on the grants' model, [`HasGrants`] what it writes on the
//! target, whose `granted(user, level)` is the condition "the user holds
//! at least `level` on the row": the target's key among the grants'
//! targets, or, for a model that inherits (`inherits(..)`), its parent's
//! key among the parent's; for grants that walk a tree (`down(..)`), the
//! walks of [`super::Down`].

use super::levels::{LevelSet, Levels};
use crate::expr::{Cond, Expr, Op, PathRef};
use crate::key::Keyed;
use crate::meta::Model;
use crate::path::SelectItem;
use crate::query::{Query, Select};
use crate::value::Value;

/// Who asks: a user's key and the keys of their current groups. zeste-api's
/// `Identity` is one.
pub trait Grantee {
    /// The user's key; `None` for nobody signed in, who holds nothing.
    fn user_key(&self) -> Option<super::UserKey>;
    /// The keys of the user's groups.
    fn group_keys(&self) -> &super::GroupKeys;
    /// A superuser: every level in [`HasGrants`]' levels, not in
    /// `granted` (the rules give them a mode of their own).
    fn is_superuser(&self) -> bool;
}

/// Nobody signed in.
impl<G: Grantee> Grantee for Option<&G> {
    fn user_key(&self) -> Option<super::UserKey> {
        self.and_then(Grantee::user_key)
    }

    fn group_keys(&self) -> &super::GroupKeys {
        self.map_or(&super::user_key::NO_GROUP, |g| g.group_keys())
    }

    fn is_superuser(&self) -> bool {
        self.is_some_and(Grantee::is_superuser)
    }
}

/// A table of grants by its columns' names.
#[derive(Debug, Clone, Copy)]
pub struct GrantsTable {
    /// The table.
    pub table: &'static str,
    /// The column of the object's key.
    pub target: &'static str,
    /// The column of the user's key, if grants go to users.
    pub user: Option<&'static str>,
    /// The column of the group's key, if grants go to groups.
    pub group: Option<&'static str>,
    /// The column of the level.
    pub level: &'static str,
}

impl GrantsTable {
    /// A column of the table.
    fn col(&self, col: &'static str) -> Expr {
        Expr::Col(PathRef {
            root: self.table,
            hops: Vec::new(),
            col,
        })
    }

    /// Who the grant is for: the user, or one of their groups. `None`
    /// for nobody.
    pub fn whose(&self, grantee: &dyn Grantee) -> Option<Cond> {
        let me = grantee.user_key()?;
        let mut whose = Vec::new();
        if let Some(user) = self.user {
            whose.push(Cond::Cmp(self.col(user), Op::Eq, Expr::Lit(me.value())));
        }
        if let Some(group) = self.group.filter(|_| !grantee.group_keys().is_empty()) {
            let groups = grantee.group_keys().values().into_iter().map(Expr::Lit);
            whose.push(Cond::In(self.col(group), groups.collect()));
        }
        Some(Cond::Or(whose))
    }

    /// The targets of the grantee's grants of one of `levels` (stored
    /// values): `SELECT target FROM grants WHERE level IN (..) AND (user
    /// = $me OR group IN (..))`. `None` when there can be none.
    pub fn holding(&self, grantee: &dyn Grantee, levels: Vec<String>) -> Option<Select> {
        if levels.is_empty() {
            return None;
        }
        let whose = self.whose(grantee)?;
        let mut select = Select::from_source(crate::query::Source::Table(self.table), &[]);
        let stored = levels.into_iter().map(|l| Expr::Lit(Value::Text(l)));
        select.filters = vec![Cond::In(self.col(self.level), stored.collect()), whose];
        select.columns = vec![SelectItem {
            expr: self.col(self.target),
            alias: None,
        }];
        Some(select)
    }
}

/// A grant of a parent object reaching its children: a tariff's grant
/// gives its storages a level. What `inherits(..)` declares.
pub struct Inherit<L> {
    /// The child's column that holds its parent's key.
    pub by: &'static str,
    /// The parent's grants.
    pub parent: GrantsTable,
    /// The parent's stored levels that give the child `level`.
    pub giving: fn(L) -> Vec<String>,
    /// What a parent's stored level gives the child.
    pub gives: fn(&str) -> LevelSet<L>,
}

/// The model of a table of grants: `#[model(grants(target = M, levels =
/// L))]` writes it.
pub trait Grants: Model {
    /// The model the grants are on.
    type Target: Keyed;
    /// Its levels.
    type Level: Levels;
    /// Its columns.
    const COLUMNS_OF: GrantsTable;

    /// What its target inherits from parents (`inherits(..)`).
    fn inherits() -> Vec<Inherit<Self::Level>> {
        Vec::new()
    }

    /// How the grants walk the target's tree (`down(..)`); `None`: each
    /// grant reaches its own object only.
    fn down() -> Option<super::Down> {
        None
    }
}

/// A model whose objects have grants: its `granted(user, level)`.
/// `#[model(grants(target = Self, ..))]` on the grants' model writes it
/// (both in one crate).
pub trait HasGrants: Keyed + Sized {
    /// The table of its grants.
    type Grants: Grants<Target = Self>;

    /// The rows on which `user` holds at least `level`: a grant of theirs
    /// or of one of their groups of a level that brings it, on the row
    /// or on a parent it inherits from. Nobody signed in holds nothing.
    /// The superuser is not special: a rule gives them their own mode.
    fn granted(user: &impl Grantee, level: <Self::Grants as Grants>::Level) -> Cond {
        let key = |col| {
            Expr::Col(PathRef {
                root: Self::TABLE,
                hops: Vec::new(),
                col,
            })
        };
        let own = <Self::Grants as Grants>::COLUMNS_OF;
        if let Some(down) = <Self::Grants as Grants>::down() {
            let inherits = <Self::Grants as Grants>::inherits();
            return down.granted::<Self, _>(&own, &inherits, user, level);
        }
        let mut any = Vec::new();
        if let Some(sub) = own.holding(user, stored(level.granted_by())) {
            any.push(Cond::InSub(key(Self::PK), Box::new(sub)));
        }
        for inherit in <Self::Grants as Grants>::inherits() {
            if let Some(sub) = inherit.parent.holding(user, (inherit.giving)(level)) {
                any.push(Cond::InSub(key(inherit.by), Box::new(sub)));
            }
        }
        match any.is_empty() {
            true => Cond::Const(false),
            false => Cond::Or(any),
        }
    }

    /// The tables its grants are read from: its own grants', its parents'.
    fn grants_tables() -> Vec<&'static str> {
        let own = <Self::Grants as Grants>::COLUMNS_OF.table;
        let parents = <Self::Grants as Grants>::inherits()
            .into_iter()
            .map(|i| i.parent.table);
        std::iter::once(own).chain(parents).collect()
    }

    /// The keys of the rows [`HasGrants::granted`] keeps: for a model
    /// read through its relation to this one
    /// (`Order::process_id().in_sub(OrderProcess::granted_keys(user, Read))`).
    fn granted_keys(user: &impl Grantee, level: <Self::Grants as Grants>::Level) -> Select {
        let query = Query::<Self>::all().filter(Self::granted(user, level));
        keys_of::<Self>(query.as_select().clone())
    }
}

/// The values of a set of levels, as stored.
pub fn stored<L: Levels>(levels: LevelSet<L>) -> Vec<String> {
    levels.iter().map(|l| l.value().to_owned()).collect()
}

/// The keys of the rows of `M` that `cond` keeps: a page of objects
/// narrowed by a grants' condition (the levels of a page).
pub fn keys_where<M: Model>(cond: Cond) -> Select {
    keys_of::<M>(Query::<M>::all().filter(cond).as_select().clone())
}

/// A query of `M` reduced to its key.
fn keys_of<M: Model>(mut select: Select) -> Select {
    select.columns = vec![SelectItem {
        expr: Expr::Col(PathRef {
            root: M::TABLE,
            hops: Vec::new(),
            col: M::PK,
        }),
        alias: None,
    }];
    select
}

/// The parent's stored levels that give the child `level`, by the arrows
/// of `inherits(..)`: any level that brings one of an arrow's parent
/// levels, for each arrow whose child level brings `level`.
pub fn inherited_giving<P: Levels, L: Levels>(
    arrows: &[(LevelSet<P>, L)],
    level: L,
) -> Vec<String> {
    let mut parents = LevelSet::<P>::empty();
    for (from, _) in arrows.iter().filter(|(_, to)| to.brings().contains(level)) {
        for p in from.iter() {
            parents = parents.union(p.granted_by());
        }
    }
    stored(parents)
}

/// What a parent's stored level gives the child: each arrow's level (and
/// what it brings) whose parent levels the stored one brings.
pub fn inherited_gives<P: Levels, L: Levels>(
    arrows: &[(LevelSet<P>, L)],
    stored: &str,
) -> LevelSet<L> {
    let Some(level) = P::choice(stored) else {
        return LevelSet::empty();
    };
    let has = level.brings();
    let mut out = LevelSet::empty();
    for (from, to) in arrows {
        if !has.intersection(*from).is_empty() {
            out.grant(*to);
        }
    }
    out
}
