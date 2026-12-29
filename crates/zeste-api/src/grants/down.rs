//! The levels of a page of objects whose grants walk a tree (`down(..)`):
//! one query per level, each the page's objects that
//! `M::granted(user, level)` keeps. The levels are then what the condition
//! says, whatever the tree's cuts and inheritances: the two cannot disagree
//! (a walk up the tree would be a second one to keep in step; a query per
//! level is as cheap for a page).
//!
//! [`holds`]: whether the request's user holds a level on one object, for
//! the hooks (any grants, walking a tree or not).

use std::collections::HashMap;
use std::hash::Hash;

use zeste_db::FromColumn;
use zeste_query::{Cond, Expr, Grants, HasGrants, Key, LevelSet, Levels, PathRef};

use super::LevelOf;
use crate::{ApiError, Ctx};

/// The key column of `M`.
fn pk<M: HasGrants>() -> Expr {
    Expr::Col(PathRef {
        root: M::TABLE,
        hops: Vec::new(),
        col: M::PK,
    })
}

/// The keys among `ids` on which the user holds `level`.
async fn holding<M>(ctx: &Ctx, ids: &[M::Key], level: LevelOf<M>) -> Result<Vec<M::Key>, ApiError>
where
    M: HasGrants,
    M::Key: FromColumn,
{
    let page = ids.iter().map(|k| Expr::Lit(k.value())).collect();
    let granted = M::granted(&ctx.user.as_ref(), level);
    let select =
        zeste_query::grants::keys_where::<M>(Cond::And(vec![Cond::In(pk::<M>(), page), granted]));
    let rows: Vec<(M::Key,)> = ctx.db.rows(&select).await?;
    Ok(rows.into_iter().map(|(k,)| k).collect())
}

/// Each of `ids`' levels, one query per level.
pub(super) async fn walked<M>(
    ctx: &Ctx,
    ids: Vec<M::Key>,
) -> Result<HashMap<M::Key, LevelSet<LevelOf<M>>>, ApiError>
where
    M: HasGrants,
    M::Key: FromColumn + Hash,
{
    let mut out: HashMap<M::Key, LevelSet<LevelOf<M>>> = HashMap::new();
    for level in LevelOf::<M>::ALL.iter().copied() {
        for key in holding::<M>(ctx, &ids, level).await? {
            out.entry(key).or_default().grant(level);
        }
    }
    Ok(out)
}

/// Whether the request's user holds `level` on the object `id`: a grant,
/// an inherited one, or one down the tree. A superuser is not special
/// here, as in `granted` (the rules give them their own mode).
pub async fn holds<M>(ctx: &Ctx, id: M::Key, level: LevelOf<M>) -> Result<bool, ApiError>
where
    M: HasGrants,
    M::Key: FromColumn,
{
    Ok(!holding::<M>(ctx, &[id], level).await?.is_empty())
}

/// Whether `M`'s grants walk its tree.
pub(super) fn walks<M: HasGrants>() -> bool {
    <M::Grants as Grants>::down().is_some()
}
