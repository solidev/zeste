//! [`PageConfig`]: a resource's page sizes and, when it says them, its mode,
//! its count and the most rows its list answers unpaged
//! (`#[resource(page_size = …, pagination = …, max_rows = …)]`); what it
//! resolves against the application's [`Paging`], and the size, limit and
//! offset a request asks for, capped and checked.

use std::time::Duration;

use super::{Count, LIMIT_PARAM, OFFSET_PARAM, PAGE_SIZE_PARAM, Pagination, Paging};
use crate::error::ApiError;
use crate::params::QueryParams;
use crate::params::RawParams as _;

/// A resource's pagination: its sizes, and its mode and count when it says
/// them (`None`: the application's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageConfig {
    /// How many objects a page holds when the request does not say.
    pub size: u64,
    /// How many a request may ask for at most.
    pub max_size: u64,
    /// Its mode, when it says one.
    pub pagination: Option<Pagination>,
    /// Its count, when it says one.
    pub count: Option<Count>,
    /// Without pagination, the most rows its list answers (`max_rows`):
    /// more is a 400. Required by the derive with `pagination = none`,
    /// and by `zeste check` when the application's default is none.
    pub max_rows: Option<u64>,
    /// How long a page may be looked for along the index of its order
    /// (`walk`): past it, its rows are found first, then sorted.
    pub walk: Option<Duration>,
}

impl Default for PageConfig {
    fn default() -> Self {
        PageConfig::DEFAULT
    }
}

impl PageConfig {
    /// 100 rows a page, 50,000 at most, the application's mode and count.
    pub const DEFAULT: PageConfig = PageConfig {
        size: 100,
        max_size: 50_000,
        pagination: None,
        count: None,
        max_rows: None,
        walk: None,
    };

    /// The same sizes, in this mode.
    pub const fn by(mut self, pagination: Pagination) -> PageConfig {
        self.pagination = Some(pagination);
        self
    }

    /// The same, counted so.
    pub const fn counted(mut self, count: Count) -> PageConfig {
        self.count = Some(count);
        self
    }

    /// The same, a page looked for along the index of its order for this
    /// long at most: past it, its rows are found first
    /// ([`Query::found_first`](zeste_query::Query::found_first)). For a
    /// list of a large table, whose filters may keep few rows.
    pub const fn walking(mut self, limit: Duration) -> PageConfig {
        self.walk = Some(limit);
        self
    }

    /// Its mode: its own, or the application's.
    pub fn pagination(&self, defaults: Paging) -> Pagination {
        self.pagination.unwrap_or(defaults.pagination)
    }

    /// How it counts: its own, or the application's.
    pub fn counting(&self, defaults: Paging) -> Count {
        self.count.unwrap_or(defaults.count)
    }

    /// The most rows read from the start in one query, an export's or
    /// an unpaged list's: `max_rows` without pagination (the largest page
    /// when it is missing, which `zeste check` refuses), the largest page
    /// otherwise.
    pub fn most_rows(&self, defaults: Paging) -> u64 {
        match self.pagination(defaults) {
            Pagination::None => self.max_rows.unwrap_or(self.max_size),
            _ => self.max_size,
        }
    }

    /// The page size asked for by the request (`page_size`).
    pub fn size_for(&self, params: &QueryParams) -> u64 {
        params
            .get(PAGE_SIZE_PARAM)
            .and_then(|raw| raw.trim().parse::<u64>().ok())
            .filter(|n| *n > 0)
            .map_or(self.size, |n| n.min(self.max_size))
    }

    /// The `limit` asked for: the default size without one, capped at the
    /// maximum; one that is not a number from 1 is a 400.
    pub fn limit_for(&self, params: &QueryParams) -> Result<u64, ApiError> {
        match params.value(LIMIT_PARAM).map(str::trim) {
            None => Ok(self.size),
            Some(raw) => match raw.parse::<u64>() {
                Ok(n) if n > 0 => Ok(n.min(self.max_size)),
                _ => {
                    let (max, raw) = (self.max_size, raw.to_owned());
                    Err(ApiError::BadRequest(crate::Msg::Limit { max, raw }.into()))
                }
            },
        }
    }
}

/// The `offset` asked for: 0 without one; one that is not a number is a
/// 400.
pub(super) fn offset_for(params: &QueryParams) -> Result<u64, ApiError> {
    match params.value(OFFSET_PARAM).map(str::trim) {
        None => Ok(0),
        Some(raw) => raw.parse::<u64>().map_err(|_| {
            let raw = raw.to_owned();
            ApiError::BadRequest(crate::Msg::Offset { raw }.into())
        }),
    }
}
