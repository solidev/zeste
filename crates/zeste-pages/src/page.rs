//! [`Page`]: a page of a site, its name, its path in each language, what
//! answers it.

use std::future::Future;
use std::sync::Arc;

use super::call::PageCall;
use super::html::{Html, PageError};
use super::lang::{OneLanguage, SiteLanguage};
use zeste::api::BoxFuture;

/// What answers a page.
pub(super) type Handler<L> =
    Arc<dyn Fn(PageCall<L>) -> BoxFuture<'static, Result<Html, PageError>> + Send + Sync>;

/// A page: its name (what its URLs are written by), its method, its path
/// in each language (`{segment}` parts, the same in every language), its
/// handler.
pub struct Page<L: SiteLanguage = OneLanguage> {
    pub(super) name: &'static str,
    pub(super) post: bool,
    pub(super) paths: Vec<Option<String>>,
    pub(super) handler: Option<Handler<L>>,
    /// The same for everyone, kept this long ([`Page::cached`]).
    pub(super) cached: Option<std::time::Duration>,
    /// The tables a kept page reads ([`Page::reads`]).
    pub(super) reads: Vec<&'static str>,
    /// Never kept, by anyone ([`Page::personal`]).
    pub(super) personal: bool,
    /// Who shares a kept page ([`Page::by`]): everyone, by default.
    #[cfg(feature = "cache")]
    pub(super) by: zeste_cache::By,
    /// Who may read it ([`Page::allow`]): anyone when empty.
    pub(super) allow: Vec<zeste::api::Who>,
    /// How often one user, or one address, may ask ([`Page::throttle`]).
    pub(super) throttle: Option<Result<zeste::api::Rate, String>>,
}

impl<L: SiteLanguage> Page<L> {
    /// A page read with `GET`, named `name`.
    pub fn get(name: &'static str) -> Page<L> {
        Page {
            name,
            post: false,
            paths: vec![None; L::ALL.len()],
            handler: None,
            cached: None,
            reads: Vec::new(),
            personal: false,
            #[cfg(feature = "cache")]
            by: zeste_cache::By::Everyone,
            allow: Vec::new(),
            throttle: None,
        }
    }

    /// A page `POST`ed to (a form's), named `name`.
    pub fn post(name: &'static str) -> Page<L> {
        Page {
            post: true,
            ..Page::get(name)
        }
    }

    /// Its path in `lang`, after the language's prefix: `""` for its root,
    /// `"ingredient-cosmetique/{slug}"`. Each language says one.
    pub fn path(mut self, lang: L, path: &str) -> Page<L> {
        self.paths[lang.index()] = Some(path.trim_matches('/').to_owned());
        self
    }

    /// The same path in every language (a code, a number: no word to
    /// translate).
    pub fn every_path(mut self, path: &str) -> Page<L> {
        for at in 0..L::ALL.len() {
            self.paths[at] = Some(path.trim_matches('/').to_owned());
        }
        self
    }

    /// Its master's path given to each language that has none; the codes
    /// of those languages (`` `en`, `es` ``), `None` when every language
    /// had one, or the master has none (`zeste check`'s problem).
    pub(super) fn fill_from_master(&mut self) -> Option<String> {
        let master = self.paths.first()?.clone()?;
        let mut missing = Vec::new();
        for (at, path) in self.paths.iter_mut().enumerate() {
            if path.is_none() {
                *path = Some(master.clone());
                missing.push(format!("`{}`", L::ALL[at].code()));
            }
        }
        (!missing.is_empty()).then(|| missing.join(", "))
    }

    /// The page is the same for everyone (a public page), kept `ttl`: by
    /// a CDN (`s-maxage`, `stale-while-revalidate`), and with the cache
    /// plugin in its store, until a write to a table it [reads](Page::reads).
    /// A browser asks again, and gets a 304 when nothing changed.
    pub fn cached(mut self, ttl: std::time::Duration) -> Page<L> {
        self.cached = Some(ttl);
        self.personal = false;
        self
    }

    /// Tables a kept page depends on that its statements do not name
    /// (those they name are recorded, `zeste::db::record`): a committed
    /// write to one makes it stale, in every process sharing the store.
    pub fn reads(mut self, tables: &[&'static str]) -> Page<L> {
        self.reads.extend_from_slice(tables);
        self
    }

    /// Who shares the kept page ([`By`](zeste_cache::By)): everyone by
    /// default (what [`Page::cached`] says); `By::User`, `By::Groups` or a
    /// key of the application's (`By::custom`) keep it in the cache's
    /// store per user, per groups, per key, and send it `private,
    /// no-cache` (no CDN keeps it). The page's handler sees the user
    /// whatever `by` says: the key must hold what the page depends on.
    /// `By::Mode` is a resource's: `zeste check` refuses it on a page.
    #[cfg(feature = "cache")]
    pub fn by(mut self, by: zeste_cache::By) -> Page<L> {
        self.by = by;
        self
    }

    /// Is a kept page the same for everyone (a CDN may keep it)?
    pub(super) fn for_everyone(&self) -> bool {
        #[cfg(feature = "cache")]
        return matches!(self.by, zeste_cache::By::Everyone);
        #[cfg(not(feature = "cache"))]
        true
    }

    /// The page is its reader's (an account, a basket): `Cache-Control:
    /// private, no-store`, never kept.
    pub fn personal(mut self) -> Page<L> {
        self.personal = true;
        self.cached = None;
        self
    }

    /// What answers it: `async fn(PageCall<L>) -> Result<Html, PageError>`.
    pub fn to<F, Fut>(mut self, handler: F) -> Page<L>
    where
        F: Fn(PageCall<L>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Html, PageError>> + Send + 'static,
    {
        self.handler = Some(Arc::new(move |call| Box::pin(handler(call))));
        self
    }
}
