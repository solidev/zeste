//! Pagination: by pages, by limit and offset, or by a cursor; every answer
//! in zeste's envelope, `{parameters, nav, results}` (the shape of a real
//! Django application's `CustomPagination`, kept for its front end).
//!
//! A resource says its mode (`#[resource(pagination = cursor)]`), or takes
//! the application's ([`Application::pagination`](crate::Application::pagination),
//! pages when nothing says). A client does not choose it.
//!
//! - **Pages** (`?page=3&page_size=50`): `nav {size, page, next, prev,
//!   count, pages}`. `page_size` missing, invalid or not positive falls
//!   back to the default and is capped at the maximum; a page that does not
//!   exist gives the first one.
//! - **Limit and offset** (`?limit=50&offset=100`): `nav {limit, offset,
//!   next, prev, count}`, `next` and `prev` offsets. A `limit` or an
//!   `offset` that is not a number is a 400.
//! - **None** (`pagination = none`): the list answers a bare array, every
//!   row the filters keep, `max_rows` at most (more is a 400 that asks to
//!   filter, and a warning in the log): DRF's `pagination_class = None`,
//!   for short lists a front reads whole.
//! - **Cursor** (`?cursor=…&page_size=50`): `nav {size, next, prev}`, the
//!   two cursors; no count, no page number. Keyset pagination: the cursor
//!   holds the values of the ordering's columns at the edge of the page
//!   (the ordering ends with the key, so they name one row), the next page
//!   is the rows after them, read from an index as the first page is.
//!
//! The count of the first two ([`Count`]): exact (`COUNT(*)`), PostgreSQL's
//! estimate (`EXPLAIN`'s plan rows, `nav.estimate` true), or none (`count`
//! and `pages` null, `?page=last` refused).
//!
//! The modes ([`Pagination`]), the counts ([`Count`]), the application's
//! defaults ([`Paging`]) and the parameters' names are here; the rest by
//! concern: `config.rs` ([`PageConfig`], a resource's sizes), `nav.rs`
//! (what an answer says of its page), `page.rs` ([`Page`], the envelope, and
//! the `nav` schemas), `read.rs` (reading a page in each mode, and every row of a list
//! without pagination), `cursor.rs` (keyset pagination), `check.rs` and
//! `unpaged.rs` (what `zeste check` says).

mod check;
mod config;
mod cursor;
mod nav;
mod page;
mod read;
#[cfg(test)]
mod tests;
mod unpaged;
mod walk;

use crate::auth::Ctx;

pub use check::problems;
pub use config::PageConfig;
pub use cursor::beyond;
pub use nav::{CursorNav, Nav, OffsetNav, PageNav, Parameters};
pub use page::Page;
pub(crate) use page::{NavSchema, parameters_schema};
pub(crate) use read::every_row;
pub use read::page_of;

/// The page number's parameter, for pages.
pub const PAGE_PARAM: &str = "page";
/// The page size's parameter, for pages and a cursor.
pub const PAGE_SIZE_PARAM: &str = "page_size";
/// The limit's parameter, for limit and offset.
pub const LIMIT_PARAM: &str = "limit";
/// The offset's parameter, for limit and offset.
pub const OFFSET_PARAM: &str = "offset";
/// The cursor's parameter, for a cursor.
pub const CURSOR_PARAM: &str = "cursor";

/// The query parameters a list reads for its pagination, whatever its
/// mode: an export reads every row unless the request names one.
pub const PARAMS: [&str; 5] = [
    PAGE_PARAM,
    PAGE_SIZE_PARAM,
    LIMIT_PARAM,
    OFFSET_PARAM,
    CURSOR_PARAM,
];

/// How a list is cut: `#[resource(pagination = pages | limit_offset |
/// cursor | none)]`, or the application's [`Paging`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pagination {
    /// `?page=N|last&page_size=N` (Django's `PageNumberPagination`).
    #[default]
    Pages,
    /// `?limit=N&offset=N` (DRF's `LimitOffsetPagination`).
    LimitOffset,
    /// `?cursor=…&page_size=N` (DRF's `CursorPagination`): keyset, no
    /// count, the cost of a page the same at any depth.
    Cursor,
    /// Not cut: a bare array of every row, `max_rows` at most (DRF's
    /// `pagination_class = None`). A page asked by hand
    /// ([`Ctx::paginate`](crate::Ctx::paginate)) in this mode is one of
    /// pages: a [`Page`] is in the envelope.
    None,
}

impl Pagination {
    /// Its name in `#[resource(pagination = …)]`.
    pub fn name(self) -> &'static str {
        match self {
            Pagination::Pages => "pages",
            Pagination::LimitOffset => "limit_offset",
            Pagination::Cursor => "cursor",
            Pagination::None => "none",
        }
    }
}

/// How a list of pages or of offsets counts its rows: `#[resource(count =
/// exact | estimate | none)]`, or the application's [`Paging`]. A cursor
/// never counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Count {
    /// `SELECT COUNT(*)` with the filters: right, and as slow as reading
    /// every row the filters keep.
    #[default]
    Exact,
    /// PostgreSQL's estimate of the filtered query (`EXPLAIN`'s plan rows):
    /// read from the statistics, close on plain filters, a guess on others;
    /// `nav.estimate` says so.
    Estimate,
    /// No count: `count` and `pages` are null, `?page=last` is refused.
    None,
}

impl Count {
    /// Its name in `#[resource(count = …)]`.
    pub fn name(self) -> &'static str {
        match self {
            Count::Exact => "exact",
            Count::Estimate => "estimate",
            Count::None => "none",
        }
    }
}

/// The application's defaults, for the resources that do not say theirs
/// ([`Application::pagination`](crate::Application::pagination),
/// [`Application::count`](crate::Application::count)): a service of every
/// request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Paging {
    /// The mode of the resources that do not say theirs.
    pub pagination: Pagination,
    /// The count of the resources that do not say theirs.
    pub count: Count,
    /// The most rows a streamed export (CSV) sends; `None`, every row
    /// ([`Application::export_max_rows`](crate::Application::export_max_rows)).
    pub export_max_rows: Option<u64>,
}

impl Paging {
    /// The defaults of the request's application: pages, counted, when it
    /// says nothing (or outside a request).
    pub fn of(ctx: &Ctx) -> Paging {
        ctx.service::<Paging>().copied().unwrap_or_default()
    }
}

// --- Reading a page --------------------------------------------------------

// --- What `check` says -----------------------------------------------------

// --- The cursor ------------------------------------------------------------
