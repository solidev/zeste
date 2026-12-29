//! `latest` and `earliest`: the row of a query whose value is the
//! greatest or the least, as Django's `latest("dateend")`.

use zeste_query::path::{NotNull, Prefix};
use zeste_query::{Model, Navigable, OrderKeys, Query};

use super::super::row::FromRow;
use crate::{Db, Error};

impl Db {
    /// The row whose `by` is the greatest, if there is one: Django's
    /// `latest("dateend")`, written `db.latest(&q, |t| t.dateend())`.
    ///
    /// `by` is given the model's path: it answers a column, a column
    /// reached through relations to one, or a tuple of them (ordered by
    /// the first, then the next). The query's own order is replaced. A
    /// row whose value is NULL is not the latest: the nulls come last
    /// (`DESC NULLS LAST`), where Django's puts them first.
    pub async fn latest<M, K>(
        &self,
        query: &Query<M>,
        by: impl FnOnce(M::Path<NotNull>) -> K,
    ) -> Result<Option<M>, Error>
    where
        M: Model + Navigable + FromRow,
        K: OrderKeys,
    {
        self.extreme(query, by, true).await
    }

    /// The row whose `by` is the least, if there is one: Django's
    /// `earliest("date")`. The nulls come last, as `latest`'s.
    pub async fn earliest<M, K>(
        &self,
        query: &Query<M>,
        by: impl FnOnce(M::Path<NotNull>) -> K,
    ) -> Result<Option<M>, Error>
    where
        M: Model + Navigable + FromRow,
        K: OrderKeys,
    {
        self.extreme(query, by, false).await
    }

    /// What `latest` (`desc`) and `earliest` share.
    async fn extreme<M, K>(
        &self,
        query: &Query<M>,
        by: impl FnOnce(M::Path<NotNull>) -> K,
        desc: bool,
    ) -> Result<Option<M>, Error>
    where
        M: Model + Navigable + FromRow,
        K: OrderKeys,
    {
        let keys = by(M::at::<NotNull>(Prefix::root::<M>()));
        let mut rows = self.all(&query.clone().for_extreme(keys, desc)).await?;
        Ok(rows.pop())
    }
}
