//! [`Pages`]: a site's pages together, the prefix of each language, its
//! error pages; matching a path to a page, writing a page's URL,
//! and the problems `zeste check` says.

use std::future::Future;
use std::sync::Arc;

use super::call::PageCall;
use super::html::{Html, PageError};
use super::lang::{OneLanguage, SiteLanguage};
use super::page::Page;
use zeste::api::{BoxFuture, Plugin, Setup, TrailingSlash};

mod chosen;
mod find;
mod guarded;
mod include;
mod listed;
mod overlaps;
mod root;

pub(super) use chosen::CHOOSES;

/// What answers an error page, given the error.
pub(super) type ErrorPage<L> =
    Arc<dyn Fn(PageCall<L>, PageError) -> BoxFuture<'static, Html> + Send + Sync>;

/// The `detail` of a JSON error, in a language ([`Pages::json_detail`]).
pub(super) type JsonDetail<L> = Arc<dyn Fn(u16, L) -> Option<String> + Send + Sync>;

/// The pages plugin: see [`zeste::pages`](crate).
pub struct Pages<L: SiteLanguage = OneLanguage> {
    pub(super) pages: Vec<Page<L>>,
    /// Each language's prefix: `""` for the master, `/en` for another.
    pub(super) prefixes: Vec<String>,
    /// The page of each status that has one ([`Pages::status_page`],
    /// [`Pages::not_found`]).
    pub(super) status_pages: Vec<(u16, ErrorPage<L>)>,
    /// The page of every other error ([`Pages::error`]).
    pub(super) error: Option<ErrorPage<L>>,
    /// The paths whose errors are JSON ([`Pages::json_under`]).
    pub(super) json_under: Vec<String>,
    /// The application's words for a JSON error's `detail`.
    pub(super) json_detail: Option<JsonDetail<L>>,
    /// The site's origin (`https://example.org`), for absolute URLs.
    pub(super) origin: Option<String>,
    /// Whether its paths end with a `/` ([`Pages::trailing_slash`]).
    pub(super) slash: TrailingSlash,
    /// What `zeste check` says of the pages included ([`Pages::include`]).
    pub(super) included: Vec<String>,
    /// What `zeste check` warns of: a page without its path in a language,
    /// served at the master's ([`Pages::page`]).
    pub(super) warned: Vec<String>,
    /// The links written outside its pages ([`Pages::link`]).
    pub(super) links: Vec<super::links::Declared>,
    /// The page an anonymous reader a page refuses is sent to
    /// ([`Pages::sign_in`]).
    pub(super) sign_in: Option<&'static str>,
}

impl<L: SiteLanguage> Default for Pages<L> {
    fn default() -> Pages<L> {
        Pages::new()
    }
}

impl<L: SiteLanguage> Pages<L> {
    /// No page yet; the master at the root, each other language under its
    /// code (`/en`).
    pub fn new() -> Pages<L> {
        let prefixes = L::ALL
            .iter()
            .map(|lang| match lang.index() {
                0 => String::new(),
                _ => format!("/{}", lang.code()),
            })
            .collect();
        Pages {
            pages: Vec::new(),
            prefixes,
            status_pages: Vec::new(),
            error: None,
            json_under: Vec::new(),
            json_detail: None,
            origin: None,
            slash: TrailingSlash::Never,
            included: Vec::new(),
            warned: Vec::new(),
            links: Vec::new(),
            sign_in: None,
        }
    }

    /// The site's origin (`https://example.org`): what
    /// [`PageCall::absolute`] writes before a path (a sitemap's, a feed's
    /// URLs). Without it, the request's `Host` (and
    /// `X-Forwarded-Proto`, else https).
    pub fn origin(mut self, origin: &str) -> Pages<L> {
        self.origin = Some(origin.trim_end_matches('/').to_owned());
        self
    }

    /// A page of the site. A language it has no path in serves it at the
    /// master's path (under the language's prefix), which `zeste check`
    /// warns of: a word forgotten, or a path the same in every language
    /// that could say `every_path`.
    pub fn page(mut self, mut page: Page<L>) -> Pages<L> {
        if let Some(missing) = page.fill_from_master() {
            self.warned.push(format!(
                "the page `{}` has no path in {missing}: served at the master's (`{}`); \
                 `.path(Lang::…, \"…\")` for each language, or `.every_path(\"…\")`",
                page.name,
                page.paths[0].as_deref().unwrap_or_default()
            ));
        }
        self.pages.push(page);
        self
    }

    /// Where `lang`'s pages live: `"/english"`, `""` (the root).
    ///
    /// When every language has a prefix, `/` sends to the home (the page
    /// of path `""`) of the visitor's language: the one chosen on the site
    /// ([`PageCall::switch_url`]), the user's
    /// (`Application::user_language`), the browser's (`Accept-Language`),
    /// else the master. A route of the application at `/` comes first.
    pub fn prefix(mut self, lang: L, prefix: &str) -> Pages<L> {
        let prefix = prefix.trim_matches('/');
        self.prefixes[lang.index()] = match prefix.is_empty() {
            true => String::new(),
            false => format!("/{prefix}"),
        };
        self
    }

    /// The 404 page: what answers a path no page serves, and a page that
    /// says [`PageError::NotFound`], in the language of the path's prefix.
    /// [`Pages::status_page`] for 404, its error not read.
    pub fn not_found<F, Fut>(self, page: F) -> Pages<L>
    where
        F: Fn(PageCall<L>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Html, PageError>> + Send + 'static,
    {
        let page = Arc::new(page);
        self.status_page(404, move |call, _| {
            let page = page.clone();
            async move { page(call).await }
        })
    }

    /// The page of the error `status` (403, 410, 429…): what answers a
    /// page that fails with it, in the language of the path's prefix, its
    /// error given. A status from 400 to 599 (`zeste check`). A client that
    /// asks for JSON gets the API's error instead.
    pub fn status_page<F, Fut>(mut self, status: u16, page: F) -> Pages<L>
    where
        F: Fn(PageCall<L>, PageError) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Html, PageError>> + Send + 'static,
    {
        self.status_pages.retain(|(s, _)| *s != status);
        self.status_pages.push((status, error_page(status, page)));
        self
    }

    /// The page of every error that has no page of its own (the 500, a
    /// failure logged; a 403 or a 410 without its page): given the error,
    /// whose [`status`](PageError::status) it reads.
    pub fn error<F, Fut>(mut self, page: F) -> Pages<L>
    where
        F: Fn(PageCall<L>, PageError) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Html, PageError>> + Send + 'static,
    {
        self.error = Some(error_page(500, page));
        self
    }

    /// The errors of the paths under `prefix` (`/api`) are the API's JSON,
    /// whatever `Accept` says: a client of the API that asks for a path no
    /// resource serves gets a JSON 404.
    pub fn json_under(mut self, prefix: &str) -> Pages<L> {
        self.json_under
            .push(format!("/{}", prefix.trim_matches('/')));
        self
    }

    /// The `detail` of the JSON errors, in the path's language: `words(404,
    /// Lang::Fr)` is `Some("Page introuvable.")`, `None` for DRF's English
    /// sentence (`"Not found."`). Every JSON error the site answers, those
    /// refused before a page (a bad token, the CSRF origin) included.
    pub fn json_detail<F>(mut self, words: F) -> Pages<L>
    where
        F: Fn(u16, L) -> Option<String> + Send + Sync + 'static,
    {
        self.json_detail = Some(Arc::new(words));
        self
    }

    /// Whether the site's paths end with a `/`: `/pain/seigle` (the
    /// default, [`TrailingSlash::Never`]) or `/pain/seigle/` (Django's
    /// `APPEND_SLASH`, [`TrailingSlash::Always`]). A `GET` of the other
    /// form, or with doubled slashes, is a `301` to this one; the URLs
    /// the site writes ([`PageCall::url`]) are in it.
    pub fn trailing_slash(mut self, slash: TrailingSlash) -> Pages<L> {
        self.slash = slash;
        self
    }

    /// What `zeste check` says of the site: a language without a path, a
    /// page's paths with other segments, two pages of one name or one
    /// path, a page without its handler, a link declared to a page that is
    /// not there, a page an application's route hides, pages included with error pages of their own.
    pub(super) fn problems(&self, app: &zeste::Application) -> Vec<String> {
        let mut problems = super::serve::problems(self);
        problems.extend(self.hidden(app));
        problems.extend(self.included.iter().cloned());
        problems.extend(self.guard_problems());
        problems.extend(self.link_problems());
        problems.sort();
        problems
    }
}

/// An error page from the application's handler: a page that fails
/// itself is the bare page of `fallback` (its error's status otherwise).
fn error_page<L, F, Fut>(fallback: u16, page: F) -> ErrorPage<L>
where
    L: SiteLanguage,
    F: Fn(PageCall<L>, PageError) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<Html, PageError>> + Send + 'static,
{
    let page = Arc::new(page);
    Arc::new(move |call, error| {
        let page = page.clone();
        let status = match fallback {
            500 => error.status(),
            other => other,
        };
        Box::pin(async move {
            page(call, error)
                .await
                .unwrap_or_else(|_| super::errors::plain(status))
        })
    })
}

impl<L: SiteLanguage> Plugin for Pages<L> {
    fn install(self, setup: &mut Setup<'_>) {
        let site = Arc::new(self);
        setup.service(super::links::SiteUrls::new(site.clone()));
        let checked = site.clone();
        setup.problems(move |app| checked.problems(app));
        let warned = site.clone();
        setup.warnings(move |app| {
            let mut out = warned.warned.clone();
            out.extend(warned.overlap_warnings());
            out.extend(warned.root_warning(app));
            out
        });
        let listed = site.clone();
        setup.listed("the pages", move || listed.listed());
        setup.fallback(move |call| super::serve::answer(site.clone(), call));
    }
}

#[cfg(test)]
mod tests;
