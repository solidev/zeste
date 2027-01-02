//! A page's address from outside the site: an action of the API, a job, a
//! mail. [`PageLink`] is the page, as the crate that links to it knows it;
//! [`SiteUrls`], a service of the application, writes it.
//!
//! A page writes its links with [`PageCall::url`](super::PageCall::url): one
//! that goes nowhere is seen on the page. A mail is not seen, and is not
//! taken back: a link is declared ([`Pages::link`]), `zeste check` compares
//! it with the site, and a wrong one is an error, never `#`.

use std::fmt;
use std::sync::Arc;

use zeste::api::ApiError;

use super::lang::{OneLanguage, SiteLanguage};
use super::routing::{parts, segment_name};
use super::site::Pages;

/// A page of the site, by its name and its segments, declared where it is
/// linked to: a crate of mails, below the one that has the pages.
///
/// ```ignore
/// # // from: crates/zeste/tests/page_links.rs#link
/// /// Where a password is chosen, its token in the mail.
/// pub const PASSWORD: PageLink<2> = PageLink::new("password", ["id", "token"]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageLink<const N: usize> {
    name: &'static str,
    segments: [&'static str; N],
}

impl<const N: usize> PageLink<N> {
    /// The page `name`, its segments in the order their values are given.
    pub const fn new(name: &'static str, segments: [&'static str; N]) -> PageLink<N> {
        PageLink { name, segments }
    }

    /// The page's name.
    pub const fn name(&self) -> &'static str {
        self.name
    }
}

/// The site's addresses, for what is not a page: a service the plugin
/// [`Pages`] gives, `ctx.service::<SiteUrls<Lang>>()` (`SiteUrls` alone for
/// a site in one language).
pub struct SiteUrls<L: SiteLanguage = OneLanguage> {
    site: Arc<Pages<L>>,
}

/// Why a link is not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// The site has no page of this name, in this language, with these
    /// segments.
    NoPage(&'static str),
    /// The site does not say its origin ([`Pages::origin`]): outside a page
    /// no request says where it is.
    NoOrigin,
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::NoPage(name) => write!(
                f,
                "the site has no page `{name}` with these segments: declare the link \
                 (`Pages::link`), and `zeste check` says what is wrong"
            ),
            LinkError::NoOrigin => f.write_str(NO_ORIGIN),
        }
    }
}

const NO_ORIGIN: &str = "the site does not say its origin, which an address in a mail needs: \
                         `Pages::origin(\"https://…\")`";

impl std::error::Error for LinkError {}

/// The application's fault, not the client's: a 500, logged.
impl From<LinkError> for ApiError {
    fn from(error: LinkError) -> ApiError {
        ApiError::Internal(error.to_string())
    }
}

impl<L: SiteLanguage> SiteUrls<L> {
    pub(super) fn new(site: Arc<Pages<L>>) -> SiteUrls<L> {
        SiteUrls { site }
    }

    /// The whole address (`https://example.org/fr/…`) of `link` in `lang`,
    /// `values` its segments'.
    ///
    /// A value per segment, or it does not compile:
    ///
    /// ```
    /// # use zeste_pages::{PageLink, SiteUrls};
    /// const PASSWORD: PageLink<2> = PageLink::new("password", ["id", "token"]);
    /// # fn link(site: &SiteUrls) {
    /// let _ = site.url(&PASSWORD, [&7, &"a1"]);
    /// # }
    /// ```
    ///
    /// ```compile_fail,E0308
    /// # use zeste_pages::{PageLink, SiteUrls};
    /// const PASSWORD: PageLink<2> = PageLink::new("password", ["id", "token"]);
    /// # fn link(site: &SiteUrls) {
    /// let _ = site.url(&PASSWORD, [&7]);
    /// # }
    /// ```
    pub fn url_in<const N: usize>(
        &self,
        lang: L,
        link: &PageLink<N>,
        values: [&dyn fmt::Display; N],
    ) -> Result<String, LinkError> {
        let origin = self.site.origin.as_ref().ok_or(LinkError::NoOrigin)?;
        let segments: Vec<(&str, String)> = (link.segments.iter().copied())
            .zip(values.iter().map(ToString::to_string))
            .collect();
        let path = self.site.url(lang, link.name, &segments);
        let path = path.ok_or(LinkError::NoPage(link.name))?;
        Ok(format!("{origin}{path}"))
    }
}

impl SiteUrls<OneLanguage> {
    /// The whole address of `link`, on a site in one language.
    pub fn url<const N: usize>(
        &self,
        link: &PageLink<N>,
        values: [&dyn fmt::Display; N],
    ) -> Result<String, LinkError> {
        self.url_in(OneLanguage, link, values)
    }
}

/// A link declared, whatever its segments' count.
pub(super) struct Declared {
    name: &'static str,
    segments: Vec<&'static str>,
}

impl<L: SiteLanguage> Pages<L> {
    /// A link the application writes outside the site's pages (a mail's),
    /// which `zeste check` compares with them: a page of its name, its
    /// segments, and the site's [`origin`](Pages::origin).
    pub fn link<const N: usize>(mut self, link: PageLink<N>) -> Pages<L> {
        self.links.push(Declared {
            name: link.name,
            segments: link.segments.to_vec(),
        });
        self
    }

    /// What `zeste check` says of the links declared.
    pub(super) fn link_problems(&self) -> Vec<String> {
        let mut out: Vec<String> = (self.links.iter())
            .filter_map(|link| self.link_problem(link))
            .collect();
        if !self.links.is_empty() && self.origin.is_none() {
            out.push(NO_ORIGIN.to_owned());
        }
        out
    }

    fn link_problem(&self, link: &Declared) -> Option<String> {
        let name = link.name;
        let Some(page) = self.pages.iter().find(|page| page.name == name) else {
            return Some(format!(
                "a link to the page `{name}`: the site has no page of this name"
            ));
        };
        if page.post {
            return Some(format!(
                "a link to the page `{name}`, which answers a POST: a link is a GET"
            ));
        }
        // A page's segments are the same in every language (checked with
        // the pages).
        let path = page.paths.iter().flatten().next()?;
        let of = |names: &[&str]| {
            let mut names = names.to_vec();
            names.sort_unstable();
            match names.is_empty() {
                true => "none".to_owned(),
                false => format!("`{}`", names.join("`, `")),
            }
        };
        let parts = parts(path);
        let has: Vec<&str> = parts.iter().filter_map(|part| segment_name(part)).collect();
        let (has, given) = (of(&has), of(&link.segments));
        (has != given).then(|| {
            format!("a link to the page `{name}` gives the segments {given}: the page has {has}")
        })
    }
}
