//! [`PageCall`]: what a page's handler is given: the request's context
//! (in the page's language), its segments, the URLs of the site's pages.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use super::html::PageError;
use super::lang::{OneLanguage, SiteLanguage};
use super::site::Pages;
use zeste::api::{Ctx, Request};

/// The language of a page's call: what `#[page(..)]` reads of its first
/// argument (`PageCall<Lang>`) to write its `Page<Lang>`.
pub trait OfLanguage {
    /// The site's languages.
    type Lang: SiteLanguage;
}

impl<L: SiteLanguage> OfLanguage for PageCall<L> {
    type Lang = L;
}

/// A request to a page.
pub struct PageCall<L: SiteLanguage = OneLanguage> {
    /// The request's context: its database, its user (the application's
    /// `Authenticate`), its parameters; `ctx.langs()` is the page's
    /// language, then the master.
    pub ctx: Ctx,
    /// The request, as the adapter read it (its headers, its body: a
    /// form's).
    pub request: Request,
    pub(super) site: Arc<Pages<L>>,
    pub(super) name: &'static str,
    pub(super) lang: L,
    pub(super) segments: Vec<(String, String)>,
    /// What the request made of its [`Common`](super::Common)s.
    pub(super) commons: super::common::Made,
}

/// A page's language, for a translation (`tr!(page, "…")`): its URL's;
/// on a site of one language, which says no code, the request's (its
/// context's: the application's languages, `Application::languages`).
impl<L: SiteLanguage> zeste_core::query::translate::HasLanguage for PageCall<L> {
    fn language_index(&self) -> usize {
        match self.lang.code() {
            "" => self.ctx.language_index(),
            _ => self.lang.index(),
        }
    }

    fn language_code(&self) -> &'static str {
        match self.lang.code() {
            "" => self.ctx.language_code(),
            code => code,
        }
    }

    fn translations(&self) -> Option<&'static zeste_core::query::translate::library::Libraries> {
        zeste_core::query::translate::HasLanguage::translations(&self.ctx)
    }
}

impl<L: SiteLanguage> PageCall<L> {
    /// The same call, for its error page after its handler took it.
    pub(super) fn again(&self) -> PageCall<L> {
        PageCall {
            ctx: self.ctx.clone(),
            request: self.request.clone(),
            site: self.site.clone(),
            name: self.name,
            lang: self.lang,
            segments: self.segments.clone(),
            commons: self.commons.clone(),
        }
    }

    /// The page's language: its URL's.
    pub fn lang(&self) -> L {
        self.lang
    }

    /// The page's name (`""` for the 404 page).
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The segment `name` of the page's path, read as a `T`: a value
    /// that does not parse is the 404 page. A name the page's path does
    /// not have is a failure (the 500 page): the page's code and its path
    /// disagree.
    pub fn segment<T: FromStr>(&self, name: &str) -> Result<T, PageError> {
        let (_, value) = self
            .segments
            .iter()
            .find(|(n, _)| n == name)
            .ok_or_else(|| {
                PageError::Internal(format!(
                    "the page `{}` has no segment `{{{name}}}` in its path",
                    self.name
                ))
            })?;
        zeste::api::dates::parse(value).map_err(|_| PageError::NotFound)
    }

    /// The query string's parameter `name` (`?page=2`), as sent; a kept
    /// page's key holds every parameter but those of tracking.
    pub fn query(&self, name: &str) -> Option<&str> {
        use zeste::api::params::RawParams as _;
        self.ctx.params.get(name)
    }

    /// The URL of the page `name` in this page's language, its segments
    /// filled (`[("slug", "mica")]`). A name or a segment the site does
    /// not have is logged, and gives `#`.
    pub fn url(&self, name: &str, segments: &[(&str, &dyn fmt::Display)]) -> String {
        self.url_in(self.lang, name, segments)
    }

    /// The same in `lang`.
    pub fn url_in(&self, lang: L, name: &str, segments: &[(&str, &dyn fmt::Display)]) -> String {
        let segments: Vec<(&str, String)> =
            segments.iter().map(|(n, v)| (*n, v.to_string())).collect();
        self.site.url(lang, name, &segments).unwrap_or_else(|| {
            tracing::warn!(target: "zeste::pages", "no URL for the page `{name}` with {segments:?}");
            "#".to_owned()
        })
    }

    /// This page in `lang`, for the link of a language menu: following it
    /// is a choice. On a site whose languages all have a prefix, the URL
    /// ends with `?set-lang`: zeste keeps the language in a cookie, which
    /// `/` reads ([`Pages::prefix`]), and sends to the page. Elsewhere, the
    /// page's URL.
    ///
    /// The language's home for a page that has no URL there (an error
    /// page). A page whose segments are translated (a slug per language)
    /// adds `?set-lang` to its own [`url_in`](PageCall::url_in). The
    /// `hreflang` links are [`alternates`](PageCall::alternates).
    pub fn switch_url(&self, lang: L) -> String {
        let segments: Vec<(&str, String)> = self
            .segments
            .iter()
            .map(|(n, v)| (n.as_str(), v.clone()))
            .collect();
        let url = self.site.url(lang, self.name, &segments);
        let url = url.unwrap_or_else(|| self.site.home(lang));
        match self.site.sends_from_root() {
            true => format!("{url}?{}", super::site::CHOOSES),
            false => url,
        }
    }

    /// `path` (`/en/ingredient/talc`, what [`url`](PageCall::url) writes)
    /// as an absolute URL: the site's origin ([`Pages::origin`]), else
    /// the request's host.
    pub fn absolute(&self, path: &str) -> String {
        let origin = self.site.origin.clone().unwrap_or_else(|| {
            let scheme = self.request.header("x-forwarded-proto").unwrap_or("https");
            let host = self.request.header("host").unwrap_or("localhost");
            format!("{scheme}://{host}")
        });
        format!("{origin}{path}")
    }

    /// This page in every language, its segments as they are: `(code,
    /// URL)`, for `<link rel="alternate" hreflang="…">`. A page whose
    /// segments are translated (a slug per language) writes its own with
    /// [`url_in`](PageCall::url_in).
    pub fn alternates(&self) -> Vec<(&'static str, String)> {
        let segments: Vec<(&str, String)> = self
            .segments
            .iter()
            .map(|(n, v)| (n.as_str(), v.clone()))
            .collect();
        L::ALL
            .iter()
            .filter_map(|lang| Some((lang.code(), self.site.url(*lang, self.name, &segments)?)))
            .collect()
    }
}
