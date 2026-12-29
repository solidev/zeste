//! The levels of the request's user on a page of objects ([`levels`],
//! `M::levels(ctx, &ids)` through [`GrantLevels`]): one query over the
//! objects' grants, one more per parent they inherit from, each closed
//! under what the levels bring. What `#[computed(levels = M)]` sends. The
//! superuser holds every level, nobody signed in none.

mod down;

use std::collections::HashMap;
use std::hash::Hash;

use zeste_db::FromColumn;
use zeste_query::grants::{GrantsTable, Inherit};
use zeste_query::{Grantee, Grants, HasGrants, Key, LevelSet, Levels, TextChoices, Value};

use crate::{ApiError, BoxFuture, Ctx};

/// The levels of a model's grants.
type LevelOf<M> = <<M as HasGrants>::Grants as Grants>::Level;

/// The levels of the request's user on each of `ids`: absent for an
/// object they hold nothing on.
pub async fn levels<M>(
    ctx: &Ctx,
    ids: Vec<M::Key>,
) -> Result<HashMap<M::Key, LevelSet<LevelOf<M>>>, ApiError>
where
    M: HasGrants,
    M::Key: FromColumn + Hash,
{
    let mut out: HashMap<M::Key, LevelSet<LevelOf<M>>> = HashMap::new();
    let Some(user) = ctx.user.as_ref() else {
        return Ok(out);
    };
    if ids.is_empty() {
        return Ok(out);
    }
    if user.is_superuser() {
        return Ok(ids.into_iter().map(|id| (id, LevelSet::all())).collect());
    }
    if down::walks::<M>() {
        return down::walked::<M>(ctx, ids).await;
    }
    let own = <M::Grants as Grants>::COLUMNS_OF;
    let (sql, params) = read::own(&own, user, M::Key::array(ids.clone()));
    let rows: Vec<(M::Key, String)> = ctx.db.query_sql(&sql, &params).await?;
    for (id, stored) in rows {
        if let Some(level) = LevelOf::<M>::choice(&stored) {
            out.entry(id).or_default().grant(level);
        }
    }
    for inherit in <M::Grants as Grants>::inherits() {
        add_inherited::<M>(ctx, user, &ids, &inherit, &mut out).await?;
    }
    Ok(out)
}

/// What a parent's grants give each of `ids`, added to `out`.
async fn add_inherited<M>(
    ctx: &Ctx,
    user: &crate::Identity,
    ids: &[M::Key],
    inherit: &Inherit<LevelOf<M>>,
    out: &mut HashMap<M::Key, LevelSet<LevelOf<M>>>,
) -> Result<(), ApiError>
where
    M: HasGrants,
    M::Key: FromColumn + Hash,
{
    let keys = M::Key::array(ids.to_vec());
    let (sql, params) = read::inherited(M::TABLE, M::PK, inherit, user, keys);
    let rows: Vec<(M::Key, String)> = ctx.db.query_sql(&sql, &params).await?;
    for (id, stored) in rows {
        let given = (inherit.gives)(&stored);
        let entry = out.entry(id).or_default();
        *entry = entry.union(given);
    }
    Ok(())
}

/// `M::levels(ctx, &ids)`: [`levels`], on the model whose objects have
/// grants. In the prelude.
pub trait GrantLevels: HasGrants {
    /// The levels of the request's user on each of `ids`.
    #[allow(clippy::type_complexity)]
    fn levels<'a>(
        ctx: &'a Ctx,
        ids: &'a [Self::Key],
    ) -> BoxFuture<'a, Result<HashMap<Self::Key, LevelSet<LevelOf<Self>>>, ApiError>>;

    /// Whether the request's user holds `level` on the object `id`: what a
    /// write's hook checks (`granted` on one row).
    fn holds<'a>(
        ctx: &'a Ctx,
        id: Self::Key,
        level: LevelOf<Self>,
    ) -> BoxFuture<'a, Result<bool, ApiError>>;
}

impl<M> GrantLevels for M
where
    M: HasGrants + Send + Sync + 'static,
    M::Key: FromColumn + Hash,
{
    fn levels<'a>(
        ctx: &'a Ctx,
        ids: &'a [M::Key],
    ) -> BoxFuture<'a, Result<HashMap<M::Key, LevelSet<LevelOf<M>>>, ApiError>> {
        Box::pin(levels::<M>(ctx, ids.to_vec()))
    }

    fn holds<'a>(
        ctx: &'a Ctx,
        id: M::Key,
        level: LevelOf<M>,
    ) -> BoxFuture<'a, Result<bool, ApiError>> {
        Box::pin(down::holds::<M>(ctx, id, level))
    }
}

/// The SQL of the reads: the columns are those the grants' model
/// declares, quoted.
mod read {
    use super::{Grantee, GrantsTable, Inherit, Levels, Value};

    /// `"name"`.
    fn q(name: &str) -> String {
        format!("\"{}\"", name.replace('"', ""))
    }

    /// `(g.user = $n OR g.group = ANY($m))`, its parameters pushed.
    fn whose(table: &GrantsTable, user: &dyn Grantee, params: &mut Vec<Value>) -> String {
        let mut whose = Vec::new();
        if let (Some(col), Some(me)) = (table.user, user.user_key()) {
            params.push(me.value());
            whose.push(format!("g.{} = ${}", q(col), params.len()));
        }
        if let Some(col) = table.group.filter(|_| !user.group_keys().is_empty()) {
            params.push(user.group_keys().array());
            whose.push(format!("g.{} = ANY(${})", q(col), params.len()));
        }
        match whose.is_empty() {
            true => "FALSE".to_owned(),
            false => format!("({})", whose.join(" OR ")),
        }
    }

    /// The user's grants on the objects `keys`: their targets and levels.
    pub(super) fn own(
        table: &GrantsTable,
        user: &dyn Grantee,
        keys: Value,
    ) -> (String, Vec<Value>) {
        let mut params = vec![keys];
        let whose = whose(table, user, &mut params);
        let sql = format!(
            "SELECT g.{target}, CAST(g.{level} AS text) FROM {table} g \
             WHERE g.{target} = ANY($1) AND {whose}",
            target = q(table.target),
            level = q(table.level),
            table = q(table.table),
        );
        (sql, params)
    }

    /// The user's grants on the parents of the objects `keys`: each
    /// object's key and its parent's level.
    pub(super) fn inherited<L: Levels>(
        child: &str,
        key: &str,
        inherit: &Inherit<L>,
        user: &dyn Grantee,
        keys: Value,
    ) -> (String, Vec<Value>) {
        let parent = &inherit.parent;
        let mut params = vec![keys];
        let whose = whose(parent, user, &mut params);
        let sql = format!(
            "SELECT c.{key}, CAST(g.{level} AS text) FROM {child} c \
             JOIN {table} g ON g.{target} = c.{by} WHERE c.{key} = ANY($1) AND {whose}",
            key = q(key),
            level = q(parent.level),
            child = q(child),
            table = q(parent.table),
            target = q(parent.target),
            by = q(inherit.by),
        );
        (sql, params)
    }
}

/// The loader `#[computed(levels = M)]` calls: [`levels`], by name.
#[doc(hidden)]
pub async fn __levels<M>(
    ctx: &Ctx,
    ids: Vec<M::Key>,
) -> Result<HashMap<M::Key, LevelSet<LevelOf<M>>>, ApiError>
where
    M: HasGrants,
    M::Key: FromColumn + Hash,
{
    levels::<M>(ctx, ids).await
}
