//! [`PageCall::object`]: the object a detail page shows, named by a
//! segment of its path: its key, or a slug.

use std::str::FromStr;

use zeste::db::FromRow;
use zeste::query::{Compared, Path, Query};

use super::call::PageCall;
use super::html::PageError;
use super::lang::SiteLanguage;

impl<L: SiteLanguage> PageCall<L> {
    /// The row of `query` whose `column` is the segment `segment` of the
    /// page's path: `page.object(Query::<Book>::new(), "slug",
    /// Book::slug())`. A segment that does not parse as the column's
    /// type, or no such row among those `query` may show, is the 404
    /// page; a database's error, the 500 page.
    pub async fn object<M, T, N>(
        &self,
        query: Query<M>,
        segment: &str,
        column: Path<T, N>,
    ) -> Result<M, PageError>
    where
        M: zeste::query::Model + FromRow + Send + Sync,
        T: FromStr + Compared<T>,
    {
        let value: T = self.segment(segment)?;
        let query = query.filter(column.eq(value)).limit(1);
        self.ctx.db.first(&query).await?.ok_or(PageError::NotFound)
    }
}
