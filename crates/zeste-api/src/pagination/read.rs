//! Reading a page: [`Ctx::paginate`] for a query written by hand,
//! [`page_of`] for a resource's list (its mode, its count, its columns
//! chosen by `fields`), [`every_row`] for an export and a list without
//! pagination, which are not paged.
//! A cursor's page is read by `cursor.rs`.

use zeste_db::{Db, FromPartialRow, FromRow};
use zeste_query::{Expr, Keyed, Model, OrderItem, Query};

use super::config::offset_for;
use super::cursor::cursor_page;
use super::walk::Walk;
use super::{Count, Nav, OffsetNav, PAGE_PARAM, Page, PageConfig, PageNav, Pagination, Paging};
use crate::auth::Ctx;
use crate::error::ApiError;
use crate::params::QueryParams;
use crate::params::RawParams as _;

impl Ctx {
    /// The page of `query` the request asks for, in `config`'s mode (the
    /// application's when it says none: `PageConfig::DEFAULT`): what a
    /// view's or an action's own list answers, in the envelope a
    /// resource's list has.
    ///
    /// The query's ordering is the page's, the model's key closing it (for
    /// a cursor, in the direction of its last term). A cursor follows
    /// columns of the types it holds ([`CursorValue`](crate::ordering::CursorValue)):
    /// the query is built when the action runs, where neither the compiler
    /// nor `zeste check` sees it, so a value computed or a column of
    /// another type (an array, a geometry, JSON) is a 500 at the first
    /// page that has a next one. The cursor carries the ordering's name,
    /// its terms as a list writes them (`-rank,day`).
    ///
    /// ```ignore
    /// # // from: examples/api/src/journeys/views.rs#paginate
    /// /// The delays of more than five minutes, the newest first.
    /// #[action(GET)]
    /// pub async fn late(ctx: &Ctx) -> Result<Page<WasLate>, ApiError> {
    ///     let query = Query::<Delay>::new()
    ///         .filter(Delay::minutes().gt(5))
    ///         .order_by([Delay::reported().desc()]);
    ///     let config = PageConfig::DEFAULT.by(Pagination::Cursor);
    ///     let page = ctx.paginate(query, config).await?;
    ///     Ok(page.map(|delay| WasLate {
    ///         journey: delay.journey_id,
    ///         minutes: delay.minutes,
    ///     }))
    /// }
    /// ```
    pub async fn paginate<M>(
        &self,
        query: Query<M>,
        config: PageConfig,
    ) -> Result<Page<M>, ApiError>
    where
        M: Keyed + FromRow + FromPartialRow + Send + Sync,
    {
        let mut order = query.ordering().to_vec();
        // The ordering's name, for a cursor to know it, and for its 400 to
        // say it: its terms as a list's would be written (`-rank,day`,
        // `place__name`), the key's when it has none.
        let name = match order.is_empty() {
            true => M::PK.to_owned(),
            false => order
                .iter()
                .map(|item| {
                    let sign = if item.desc { "-" } else { "" };
                    match &item.expr {
                        Expr::Col(path) => format!("{sign}{}", path.dotted()),
                        _ => format!("{sign}(expression)"),
                    }
                })
                .collect::<Vec<_>>()
                .join(","),
        };
        let key = zeste_query::PathRef {
            root: M::TABLE,
            hops: Vec::new(),
            col: M::PK,
        };
        // A cursor's key in the direction of the last term, as a list's.
        let desc = config.pagination(Paging::of(self)) == Pagination::Cursor
            && order.last().is_some_and(|last| last.desc);
        order.push(OrderItem::new(Expr::Col(key), desc, false));
        let (nav, rows) = page_of(self, query.reorder([]), order, &name, config, None).await?;
        Ok(Page::new(nav, rows))
    }
}

/// The page of `query` the request asks for (`ctx.params`), in `config`'s
/// mode: the rows, only `columns` read when given, and where they sit.
///
/// `query` is the rows of the list, filtered and unordered; `order` its
/// ordering, the key closing it (the rows in a total order); `ordering`
/// that ordering's name, which a cursor carries.
pub async fn page_of<M>(
    ctx: &Ctx,
    query: Query<M>,
    order: Vec<OrderItem>,
    ordering: &str,
    config: PageConfig,
    columns: Option<&[&'static str]>,
) -> Result<(Nav, Vec<M>), ApiError>
where
    M: Keyed + FromRow + FromPartialRow + Send + Sync,
{
    let params = &ctx.params;
    let defaults = Paging::of(ctx);
    let reading = Reading {
        ctx,
        order,
        columns,
        count: config.counting(defaults),
        walk: Walk::of(config.walk, &query),
        query,
    };
    match config.pagination(defaults) {
        // A page asked of a list without pagination (`ctx.paginate` in an
        // application whose default is none): a page is one of pages.
        Pagination::Pages | Pagination::None => {
            let (nav, rows) = reading.pages(config.size_for(params)).await?;
            Ok((Nav::Pages(nav), rows))
        }
        Pagination::LimitOffset => {
            let limit = config.limit_for(params)?;
            let offset = offset_for(params)?;
            let (nav, rows) = reading.offset(limit, offset).await?;
            Ok((Nav::Offset(nav), rows))
        }
        Pagination::Cursor => {
            let size = config.size_for(params);
            let (nav, rows) = cursor_page(
                ctx,
                reading.query,
                reading.order,
                ordering,
                size,
                columns,
                reading.walk,
            )
            .await?;
            Ok((Nav::Cursor(nav), rows))
        }
    }
}

/// A page being read by its number or by limit and offset: the rows of the
/// list, their order, the columns read, and how the list counts.
struct Reading<'a, M> {
    ctx: &'a Ctx,
    query: Query<M>,
    order: Vec<OrderItem>,
    columns: Option<&'a [&'static str]>,
    count: Count,
    walk: Walk,
}

impl<M> Reading<'_, M>
where
    M: Keyed + FromRow + FromPartialRow + Send + Sync,
{
    /// The page asked for (`page`, a number or `last`) and where it sits.
    /// Counted exactly, the page is read once the count tells which pages
    /// there are; otherwise one row more is read, to tell whether a next
    /// page exists.
    async fn pages(self, size: u64) -> Result<(PageNav, Vec<M>), ApiError> {
        let params = &self.ctx.params;
        if self.count == Count::Exact {
            let total = u64::try_from(self.ctx.db.count(&self.query).await?).unwrap_or(0);
            let nav = PageNav::resolve(params, size, total);
            let rows = self.rows(size, nav.offset()).await?;
            return Ok((nav, rows));
        }
        let estimated = self.estimated().await?;
        let pages = estimated.map(|n| n.div_ceil(size).max(1));
        let page = asked_page(params, pages)?;
        let count = self.count;
        let mut rows = self.rows(size + 1, (page - 1) * size).await?;
        let more = rows.len() as u64 > size;
        rows.truncate(size as usize);
        let nav = PageNav {
            size,
            page,
            next: more.then_some(page + 1),
            prev: (page > 1).then(|| page - 1),
            count: estimated,
            pages: pages.map(|p| p.max(page)),
            estimate: count == Count::Estimate,
        };
        Ok((nav, rows))
    }

    /// `limit` rows from `offset`, and the offsets of the pages beside.
    async fn offset(self, limit: u64, offset: u64) -> Result<(OffsetNav, Vec<M>), ApiError> {
        let prev = (offset > 0).then(|| offset.saturating_sub(limit));
        if self.count == Count::Exact {
            let total = u64::try_from(self.ctx.db.count(&self.query).await?).unwrap_or(0);
            let rows = self.rows(limit, offset).await?;
            let nav = OffsetNav {
                limit,
                offset,
                next: (offset + limit < total).then_some(offset + limit),
                prev,
                count: Some(total),
                estimate: false,
            };
            return Ok((nav, rows));
        }
        let estimated = self.estimated().await?;
        let count = self.count;
        let mut rows = self.rows(limit + 1, offset).await?;
        let more = rows.len() as u64 > limit;
        rows.truncate(limit as usize);
        let nav = OffsetNav {
            limit,
            offset,
            next: more.then_some(offset + limit),
            prev,
            count: estimated,
            estimate: count == Count::Estimate,
        };
        Ok((nav, rows))
    }

    /// PostgreSQL's estimate of the rows, when the list counts so.
    async fn estimated(&self) -> Result<Option<u64>, ApiError> {
        Ok(match self.count {
            Count::Estimate => {
                Some(u64::try_from(self.ctx.db.estimate(&self.query).await?).unwrap_or(0))
            }
            _ => None,
        })
    }

    /// `limit` rows of the list in its order, from `offset`.
    async fn rows(self, limit: u64, offset: u64) -> Result<Vec<M>, ApiError> {
        let page = self.query.order_by(self.order).limit(limit).offset(offset);
        let db = &self.ctx.db;
        match rows_of(&self.walk.first(db), &page, self.columns).await {
            Err(failed) => match self.walk.again(&failed, page) {
                Some(page) => Ok(rows_of(db, &page, self.columns).await?),
                None => Err(failed.into()),
            },
            rows => Ok(rows?),
        }
    }
}

/// The page number asked for: `last` (refused when the list does not count
/// its rows), a number from 1, or the first page.
fn asked_page(params: &QueryParams, pages: Option<u64>) -> Result<u64, ApiError> {
    Ok(match params.get(PAGE_PARAM).map(str::trim) {
        Some("last") => pages.ok_or_else(|| ApiError::BadRequest(crate::Msg::PageLast.into()))?,
        Some(raw) => raw.parse::<u64>().ok().filter(|n| *n > 0).unwrap_or(1),
        None => 1,
    })
}

/// Every row of `query` in `order`, the config's most rows at most
/// ([`PageConfig::most_rows`]): more is a 400, which says how many when
/// the list counts them, and a warning in the log naming the list
/// (`path`), seen before a client meets it. What an export and a list
/// without pagination read: from the start, in one query, whatever the
/// list's mode (no offset, no cursor to follow).
pub(crate) async fn every_row<M>(
    ctx: &Ctx,
    path: &str,
    query: Query<M>,
    order: Vec<OrderItem>,
    config: PageConfig,
    columns: Option<&[&'static str]>,
) -> Result<Vec<M>, ApiError>
where
    M: Keyed + FromRow + FromPartialRow + Send + Sync,
{
    let defaults = Paging::of(ctx);
    let max = config.most_rows(defaults);
    let rows = rows_of(
        &ctx.db,
        &query.clone().order_by(order).limit(max + 1),
        columns,
    )
    .await?;
    if rows.len() as u64 <= max {
        return Ok(rows);
    }
    let how_many = too_many(ctx, &query, config, max).await?;
    tracing::warn!(
        target: "zeste::pagination",
        "/{path}: {how_many}, more than it answers ({max}): a request refused"
    );
    let n = how_many.to_string();
    Err(ApiError::BadRequest(
        crate::Msg::TooManyRows { n, max }.into(),
    ))
}

/// How many rows a list beyond its most holds, as its 400 says it: counted
/// when the list counts exactly (an unpaged list counts as the
/// application's default), "More than {max}" otherwise.
async fn too_many<M>(
    ctx: &Ctx,
    query: &Query<M>,
    config: PageConfig,
    max: u64,
) -> Result<String, ApiError>
where
    M: Keyed + Send + Sync,
{
    let defaults = Paging::of(ctx);
    let counts = config.pagination(defaults) != Pagination::Cursor
        && config.counting(defaults) == Count::Exact;
    Ok(match counts {
        true => format!("{} rows", ctx.db.count(query).await?),
        false => format!("More than {max} rows"),
    })
}

/// The rows of a query, only `columns` read when given.
async fn rows_of<M>(
    db: &Db,
    query: &Query<M>,
    columns: Option<&[&'static str]>,
) -> Result<Vec<M>, zeste_db::Error>
where
    M: Model + FromRow + FromPartialRow + Send + Sync,
{
    Ok(match columns {
        Some(columns) => db
            .all_partial_named(query, columns)
            .await?
            .into_iter()
            .map(zeste_db::Partial::into_inner_unchecked)
            .collect(),
        None => db.all(query).await?,
    })
}
