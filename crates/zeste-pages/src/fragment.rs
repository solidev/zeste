//! A piece of a page kept on its own ([`PageCall::fragment`]): Django's
//! `{% cache %}`. An askama template is compiled and synchronous: it
//! cannot read the database nor the cache. So the piece is made in the
//! page's handler, before the template, and given to it as a
//! [`Fragment`]: HTML already escaped, which the template writes as it is
//! (`{{ menu }}`).
//!
//! ```ignore
//! # // from: examples/site/src/frame.rs#fragment
//! async fn menu(page: &PageCall<Lang>) -> Result<Fragment, PageError> {
//!     page.fragment("menu", Duration::from_secs(600))
//!         .everywhere()
//!         .by(By::Everyone)
//!         .reads(&[Category::TABLE])
//!         .html(async || {
//!             Ok(Menu {
//!                 home: page.url("home", &[]),
//!                 shelves: shelves(page).await?,
//!             })
//!         })
//!         .await
//! }
//! ```
//!
//! Its key: the fragment's name, the page's language, the page's name
//! and segments (not with [`FragmentCall::everywhere`]: a menu), who
//! shares it (`by`, everyone by default), and what the handler adds
//! ([`FragmentCall::key`]). The tables it read are recorded while it is made
//! ([`zeste::db::record`]) and kept with it, with their generations: a
//! write to one makes it stale; a fragment inside another tells the outer
//! one. Without the cache plugin, it is made each time.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use super::call::PageCall;
use super::html::PageError;
use super::lang::{OneLanguage, SiteLanguage};

/// HTML made by a template, kept or not: written as it is by a template
/// (askama's `HtmlSafe`), not escaped again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fragment(String);

impl Fragment {
    /// The HTML.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Fragment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The HTML was escaped by the template that made it.
impl askama::filters::HtmlSafe for Fragment {}

/// A fragment being made: [`PageCall::fragment`], then what makes it
/// stale and who shares it, then [`FragmentCall::html`].
pub struct FragmentCall<'a, L: SiteLanguage = OneLanguage> {
    call: &'a PageCall<L>,
    name: &'static str,
    ttl: Duration,
    reads: Vec<&'static str>,
    /// Its tags ([`FragmentCall::tag`]).
    tags: Vec<String>,
    key: String,
    /// Shared by every page ([`FragmentCall::everywhere`]).
    everywhere: bool,
    #[cfg(feature = "cache")]
    by: zeste_cache::By,
}

impl<L: SiteLanguage> PageCall<L> {
    /// A piece of the page named `name`, kept `ttl` by the cache plugin:
    /// see [`FragmentCall`].
    pub fn fragment(&self, name: &'static str, ttl: Duration) -> FragmentCall<'_, L> {
        FragmentCall {
            call: self,
            name,
            ttl,
            reads: Vec::new(),
            tags: Vec::new(),
            key: String::new(),
            everywhere: false,
            #[cfg(feature = "cache")]
            by: zeste_cache::By::Everyone,
        }
    }
}

impl<'a, L: SiteLanguage> FragmentCall<'a, L> {
    /// Tables the fragment depends on that its statements do not name
    /// (those they name are recorded): a committed write to one makes it
    /// stale.
    pub fn reads(mut self, tables: &[&'static str]) -> Self {
        self.reads.extend_from_slice(tables);
        self
    }

    /// Who shares it ([`By`](zeste_cache::By)): everyone by default. The
    /// cache does not know what the fragment shows: a menu that names its
    /// reader is `By::User`.
    #[cfg(feature = "cache")]
    pub fn by(mut self, by: zeste_cache::By) -> Self {
        self.by = by;
        self
    }

    /// A tag (`"producer:12"`): [`Cache::touch`](zeste_cache::Cache::touch)
    /// with it makes the fragment stale, and those that hold it. For what
    /// no table tells.
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    /// The same on every page (a menu, a footer): its key does not hold
    /// the page's name and segments, which it does by default (so that
    /// an ingredient's block is not another ingredient's).
    pub fn everywhere(mut self) -> Self {
        self.everywhere = true;
        self
    }

    /// What else tells two of its versions apart (a page number, an
    /// object's key): added to its key.
    pub fn key(mut self, part: impl fmt::Display) -> Self {
        self.key = format!("{}|{part}", self.key);
        self
    }

    /// The fragment: kept, or `make`'s template rendered (and kept). A
    /// template that fails to render is a failure (the 500 page).
    ///
    /// The statements `make` runs are recorded ([`zeste::db::record`]):
    /// the tables they read are kept with the fragment, with those of
    /// [`FragmentCall::reads`], and a write to one makes it stale. A
    /// fragment made inside another tells the outer one what it read.
    pub async fn html<T, F, Fut>(self, make: F) -> Result<Fragment, PageError>
    where
        T: fmt::Display,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, PageError>>,
    {
        #[cfg(feature = "cache")]
        if let Some(cache) = self.call.ctx.service::<zeste_cache::Cache>().cloned() {
            return self.through(&cache, make).await;
        }
        let _ = (
            self.call,
            self.ttl,
            &self.reads,
            &self.tags,
            &self.key,
            self.name,
            self.everywhere,
        );
        render(make().await?)
    }

    /// The fragment from the cache's store, or made and kept there.
    #[cfg(feature = "cache")]
    async fn through<T, F, Fut>(
        &self,
        cache: &zeste_cache::Cache,
        make: F,
    ) -> Result<Fragment, PageError>
    where
        T: fmt::Display,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, PageError>>,
    {
        let key = self.store_key();
        let reads = self.reads.iter().map(|t| (*t).to_owned());
        let more: Vec<String> = reads
            .chain(self.tags.iter().map(|t| zeste_cache::tag_table(t)))
            .collect();
        let made = async || render(make().await?);
        match super::entry::through(cache, &key, self.ttl, &more, made).await {
            super::entry::Got::Kept(body) => {
                Ok(Fragment(String::from_utf8_lossy(&body).into_owned()))
            }
            super::entry::Got::Made(made) => made,
        }
    }

    /// Its key in the store: its name, the page's language, the page's
    /// name and segments (unless it is everywhere), who shares it, the
    /// handler's part. The tables it read are in the entry.
    #[cfg(feature = "cache")]
    fn store_key(&self) -> String {
        let who = self.by.part(&self.call.ctx);
        let page = match self.everywhere {
            true => String::new(),
            false => format!("{}{:?}", self.call.name, self.call.segments),
        };
        let text = format!("{}|{page}|{who}|{}", self.call.lang().code(), self.key);
        format!(
            "fragment:{}:{}",
            self.name,
            zeste_cache::cached_hash(text.as_bytes())
        )
    }
}

/// A fragment made may be kept; a failure is not.
#[cfg(feature = "cache")]
impl super::entry::Keepable for Result<Fragment, PageError> {
    fn body(&self) -> Option<Vec<u8>> {
        self.as_ref().ok().map(|f| f.0.clone().into_bytes())
    }
}

/// `template` rendered.
fn render(template: impl fmt::Display) -> Result<Fragment, PageError> {
    use fmt::Write as _;
    let mut html = String::new();
    write!(html, "{template}")
        .map_err(|_| PageError::Internal("a fragment's template failed to render".to_owned()))?;
    Ok(Fragment(html))
}
