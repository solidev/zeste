//! [`Listing`]: the list of a model a page shows, read as a resource's
//! list is: the rows the page may show, its filters, its search
//! (`?search=`), its ordering (`?ordering=`), its page (`?page=`). What a
//! page set's list page runs, and what a function page calls.

use std::sync::Arc;
use std::time::Duration;

use zeste::db::{FromPartialRow, FromRow};
use zeste::query::{Expr, Keyed, Operand, OrderItem, Query, Typed};

use super::call::PageCall;
use super::html::PageError;
use super::lang::SiteLanguage;
use super::listed::Listed;
use zeste::api::ordering::{IntoOrder, OrderField, Ordering};
use zeste::api::pagination::{Nav, PageConfig, Pagination, page_of};
use zeste::api::{FilterSet, Match, Parser, SearchField};

/// A list being made: the rows a page may show, then what the request
/// may say of them, then [`rows`](Listing::rows).
///
/// ```ignore
/// # // from: examples/site/src/shelves.rs#listing
/// let list = page
///     .listing(books)
///     .filters::<BookFilters>()
///     .search(Book::title(), Match::UnaccentContains)
///     .order("title", Book::title())
///     .order("year", Book::year())
///     .default_order(&["title"])
///     .size(20)
///     .rows()
///     .await?;
/// ```
pub struct Listing<'a, M, L: SiteLanguage> {
    page: &'a PageCall<L>,
    query: Query<M>,
    /// The filters, applied to the query; what does not read, said.
    filters: Vec<Filter<M>>,
    search: Vec<SearchField>,
    ordering: Ordering,
    config: PageConfig,
}

/// A filterset read and applied: the query filtered, or what did not read.
type Filter<M> =
    Box<dyn FnOnce(Query<M>, &zeste::api::Ctx) -> (Query<M>, Option<String>) + Send + 'static>;

impl<L: SiteLanguage> PageCall<L> {
    /// The list of `query`'s rows this request asks for: see
    /// [`Listing`]. `query` is the rows the page may show
    /// (`Query::<Book>::new()`, or filtered: a member's loans).
    pub fn listing<M>(&self, query: Query<M>) -> Listing<'_, M, L> {
        Listing {
            page: self,
            query,
            filters: Vec::new(),
            search: Vec::new(),
            ordering: Ordering::none(),
            config: PageConfig::DEFAULT.by(Pagination::Pages),
        }
    }
}

impl<'a, M: Send + 'static, L: SiteLanguage> Listing<'a, M, L> {
    /// Filters read from the query string, as a resource's
    /// (`#[derive(FilterSet)]`). A value that does not read leaves its
    /// filter out, and [`Listed::problem`] says why.
    pub fn filters<F: FilterSet<M> + 'static>(mut self) -> Self {
        self.filters.push(Box::new(|query, ctx| {
            let mut parser = Parser::new(&ctx.params);
            let filters = F::parse(&mut parser);
            let problem = parser.finish().err().map(|error| match error {
                zeste::api::ApiError::Validation(errors) => errors
                    .flat_in(ctx)
                    .iter()
                    .map(|(field, message)| format!("{field}: {message}"))
                    .collect::<Vec<_>>()
                    .join(" "),
                other => other.to_string(),
            });
            (filters.apply(query, &ctx.params, ctx), problem)
        }));
        self
    }

    /// A text `?search=` looks into, and how it matches
    /// ([`Match`]: contains, starts with, without accents, full text…).
    /// Several: a term matches any of them, every term must match.
    pub fn search(mut self, field: impl Operand<String>, how: Match) -> Self {
        let expr: Expr = field.into_expr();
        self.search
            .push(SearchField::new(move || Typed::new(expr.clone()), how));
        self
    }

    /// The searchable fields of a resource or a page set
    /// (`#[search(..)]`), added to those given.
    pub fn search_fields(mut self, fields: Vec<SearchField>) -> Self {
        self.search.extend(fields);
        self
    }

    /// An ordering declared whole (`#[ordering(..)]`): its names and its
    /// default, in place of those given.
    pub fn ordering(mut self, ordering: Ordering) -> Self {
        self.ordering = ordering;
        self
    }

    /// A name `?ordering=` may give (`-name` the other way), and its
    /// column or expression.
    pub fn order(mut self, name: &'static str, by: impl IntoOrder) -> Self {
        let item: Option<OrderItem> = by.into_order();
        self.ordering.fields.push(OrderField {
            name,
            item: Arc::new(move |_| item.clone()),
            hidden: false,
        });
        self
    }

    /// The ordering when the request gives none (`&["-year", "title"]`):
    /// names given to [`order`](Self::order).
    pub fn default_order(mut self, names: &[&'static str]) -> Self {
        self.ordering.default = names.to_vec();
        self
    }

    /// How many rows a page holds (20 by default); `?page_size=` may ask
    /// for another, up to `max`.
    pub fn size(mut self, size: u64) -> Self {
        self.config.size = size;
        self.config.max_size = self.config.max_size.max(size);
        self
    }

    /// How long the page may be looked for along the index of its order:
    /// past it, its rows are found first, then sorted (a resource's
    /// `walk`). `None`, the default: as long as it takes.
    pub fn walk(mut self, limit: impl Into<Option<Duration>>) -> Self {
        self.config.walk = limit.into();
        self
    }

    /// The most rows `?page_size=` may ask for.
    pub fn max_size(mut self, max: u64) -> Self {
        self.config.max_size = max;
        self
    }
}

impl<'a, M, L> Listing<'a, M, L>
where
    M: Keyed + FromRow + FromPartialRow + Send + Sync + 'static,
    L: SiteLanguage,
{
    /// The page of rows the request asks for, and where it sits: one
    /// query for the rows, one to count them. A database's error is the
    /// 500 page.
    pub async fn rows(self) -> Result<Listed<M>, PageError> {
        let ctx = &self.page.ctx;
        let mut query = self.query;
        let mut problems = Vec::new();
        for filter in self.filters {
            let (filtered, problem) = filter(query, ctx);
            query = filtered;
            problems.extend(problem);
        }
        if let Some(cond) = zeste::api::search::condition(&self.search, &ctx.params) {
            query = query.filter(cond);
        }
        let (ordering, mut order) = self.ordering.resolve_named(ctx);
        order.push(
            zeste::query::Prefix::root::<M>()
                .col::<zeste::query::KeyOf<M>>(M::PK)
                .asc(),
        );
        let (nav, rows) = page_of(ctx, query, order, &ordering, self.config, None).await?;
        let Nav::Pages(nav) = nav else {
            return Err(PageError::Internal("a page's list is read by pages".into()));
        };
        Ok(Listed::new(self.page, rows, nav, ordering, problems))
    }
}
