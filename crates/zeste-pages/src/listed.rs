//! [`Listed`]: a page of a list, as its template reads it: the rows,
//! where they sit, what was searched and ordered, and the links to the
//! other pages and orderings, each keeping the request's other
//! parameters.

use super::call::PageCall;
use super::lang::SiteLanguage;
use super::routing::encode;
use zeste::api::pagination::{PAGE_PARAM, PageNav};
use zeste::api::search::SEARCH_PARAM;

/// A page of a list, as its template reads it: its rows, where they
/// sit, what was searched and ordered, the links to the other pages and
/// orderings.
#[derive(Debug, Clone)]
pub struct Listed<R> {
    /// The rows of the page.
    pub rows: Vec<R>,
    /// Where the page sits: its number, the next and previous, the count,
    /// the number of pages.
    pub nav: PageNav,
    /// The search as sent (`""` without one), for the search box.
    pub search: String,
    /// The ordering applied, as `?ordering=` writes it (`-year,title`).
    pub ordering: String,
    /// What did not read in the request (a filter's value): the list is
    /// shown without it, and the template may say so.
    pub problem: Option<String>,
    /// The request's path and query, for the links.
    path: String,
    query: String,
}

impl<R> Listed<R> {
    pub(super) fn new<L: SiteLanguage>(
        page: &PageCall<L>,
        rows: Vec<R>,
        nav: PageNav,
        ordering: String,
        problems: Vec<String>,
    ) -> Listed<R> {
        let search = page.query(SEARCH_PARAM).unwrap_or_default().to_owned();
        Listed {
            rows,
            nav,
            search,
            ordering,
            problem: (!problems.is_empty()).then(|| problems.join(" ")),
            path: page.request.path.clone(),
            query: page.request.query.clone(),
        }
    }

    /// The same page, each row made another (a line of the template with
    /// its URL): `list.map(|book| Line::of(&page, book))`.
    pub fn map<T>(self, f: impl FnMut(R) -> T) -> Listed<T> {
        Listed {
            rows: self.rows.into_iter().map(f).collect(),
            nav: self.nav,
            search: self.search,
            ordering: self.ordering,
            problem: self.problem,
            path: self.path,
            query: self.query,
        }
    }

    /// Whether the page has no row.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The URL of the page `number` of this list: the request's, its other
    /// parameters kept.
    pub fn page_url(&self, number: u64) -> String {
        self.with(&[(PAGE_PARAM, &number.to_string())], &[])
    }

    /// The URL of the next page; `None` on the last.
    pub fn next_url(&self) -> Option<String> {
        self.nav.next.map(|n| self.page_url(n))
    }

    /// The URL of the previous page; `None` on the first.
    pub fn prev_url(&self) -> Option<String> {
        self.nav.prev.map(|n| self.page_url(n))
    }

    /// The URL of this list ordered by `name`, from its first page: the
    /// other way (`-name`) when it is already ordered by it. A column's
    /// heading links to it.
    pub fn order_url(&self, name: &str) -> String {
        let asked = match self.ordering == name {
            true => format!("-{name}"),
            false => name.to_owned(),
        };
        self.with(&[("ordering", &asked)], &[PAGE_PARAM])
    }

    /// The request's URL with `set` set and `drop` dropped, the others
    /// kept in their order.
    fn with(&self, set: &[(&str, &str)], drop: &[&str]) -> String {
        let mut pairs: Vec<String> = self
            .query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .filter(|pair| {
                let key = pair.split('=').next().unwrap_or_default();
                !set.iter().any(|(k, _)| *k == key) && !drop.contains(&key)
            })
            .map(str::to_owned)
            .collect();
        pairs.extend(set.iter().map(|(k, v)| format!("{k}={}", encode(v))));
        match pairs.is_empty() {
            true => self.path.clone(),
            false => format!("{}?{}", self.path, pairs.join("&")),
        }
    }
}
