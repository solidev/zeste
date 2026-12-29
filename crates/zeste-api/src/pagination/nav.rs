//! What an answer says of its page (`nav`, one shape per mode: [`PageNav`],
//! [`OffsetNav`], [`CursorNav`], under [`Nav`]) and of the names of the
//! parameters it read (`parameters`, [`Parameters`]): the envelope's two
//! parts beside the results.

use serde::Serialize;

use super::{CURSOR_PARAM, LIMIT_PARAM, OFFSET_PARAM, PAGE_PARAM, PAGE_SIZE_PARAM, Pagination};
use crate::params::QueryParams;
use crate::params::RawParams as _;

fn is_false(b: &bool) -> bool {
    !*b
}

/// Where a page of pages sits among the others.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageNav {
    /// How many objects a page holds.
    pub size: u64,
    /// This page's number, from 1.
    pub page: u64,
    /// The next page's number: null on the last.
    pub next: Option<u64>,
    /// The previous page's number: null on the first.
    pub prev: Option<u64>,
    /// How many rows in all the pages: null when the list does not count.
    pub count: Option<u64>,
    /// How many pages: null when the list does not count.
    pub pages: Option<u64>,
    /// `count` and `pages` are PostgreSQL's estimate (sent only then).
    #[serde(skip_serializing_if = "is_false")]
    pub estimate: bool,
}

impl PageNav {
    /// Resolves the requested page against the number of rows, counted
    /// exactly: a page that does not exist is the first.
    pub fn resolve(params: &QueryParams, size: u64, count: u64) -> PageNav {
        // An empty result set still has one (empty) page.
        let pages = count.div_ceil(size).max(1);
        let page = match params.get(PAGE_PARAM).map(str::trim) {
            Some("last") => pages,
            Some(raw) => raw
                .parse::<u64>()
                .ok()
                .filter(|n| (1..=pages).contains(n))
                .unwrap_or(1),
            None => 1,
        };
        PageNav {
            size,
            page,
            next: (page < pages).then_some(page + 1),
            prev: (page > 1).then(|| page - 1),
            count: Some(count),
            pages: Some(pages),
            estimate: false,
        }
    }

    /// How many rows come before this page.
    pub fn offset(&self) -> u64 {
        (self.page - 1) * self.size
    }
}

/// Where a page of limit and offset sits: `next` and `prev` are offsets.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OffsetNav {
    /// How many objects a page holds.
    pub limit: u64,
    /// How many rows come before this page.
    pub offset: u64,
    /// The next page's offset: null on the last.
    pub next: Option<u64>,
    /// The previous page's offset: null on the first.
    pub prev: Option<u64>,
    /// How many rows in all: null when the list does not count.
    pub count: Option<u64>,
    /// `count` is PostgreSQL's estimate (sent only then).
    #[serde(skip_serializing_if = "is_false")]
    pub estimate: bool,
}

/// Where a page of a cursor sits: the cursors of the pages beside it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CursorNav {
    /// How many objects a page holds.
    pub size: u64,
    /// The cursor of the next page: null on the last.
    pub next: Option<String>,
    /// The cursor of the previous page: null on the first.
    pub prev: Option<String>,
}

/// Where the page sits, in its mode's words.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Nav {
    /// A page by its number.
    Pages(PageNav),
    /// A page by limit and offset.
    Offset(OffsetNav),
    /// A page by a cursor.
    Cursor(CursorNav),
}

impl Nav {
    /// How many rows the list has, when it counts them (an estimate
    /// included).
    pub fn count(&self) -> Option<u64> {
        match self {
            Nav::Pages(nav) => nav.count,
            Nav::Offset(nav) => nav.count,
            Nav::Cursor(_) => None,
        }
    }

    /// Whether there is a page after this one.
    pub fn has_next(&self) -> bool {
        match self {
            Nav::Pages(nav) => nav.next.is_some(),
            Nav::Offset(nav) => nav.next.is_some(),
            Nav::Cursor(nav) => nav.next.is_some(),
        }
    }
}

/// The names of the pagination's query parameters, sent with every page:
/// `{page, pagesize}`, `{limit, offset}` or `{cursor, pagesize}`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct Parameters {
    /// The name of the page number's parameter (`page`), when the mode reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<&'static str>,
    /// The name of the cursor's parameter (`cursor`), when the mode reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<&'static str>,
    /// The name of the page size's parameter (`page_size`), when the mode reads
    /// it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pagesize: Option<&'static str>,
    /// The name of the limit's parameter (`limit`), when the mode reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<&'static str>,
    /// The name of the offset's parameter (`offset`), when the mode reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<&'static str>,
}

impl Parameters {
    /// The names a mode reads.
    pub fn of(pagination: Pagination) -> Parameters {
        match pagination {
            Pagination::Pages => Parameters {
                page: Some(PAGE_PARAM),
                pagesize: Some(PAGE_SIZE_PARAM),
                ..Parameters::default()
            },
            Pagination::LimitOffset => Parameters {
                limit: Some(LIMIT_PARAM),
                offset: Some(OFFSET_PARAM),
                ..Parameters::default()
            },
            Pagination::Cursor => Parameters {
                cursor: Some(CURSOR_PARAM),
                pagesize: Some(PAGE_SIZE_PARAM),
                ..Parameters::default()
            },
            // Read as pages when a page is asked by hand.
            Pagination::None => Parameters::of(Pagination::Pages),
        }
    }
}
