//! Finding a site's page for a path, and writing a page's URL: the most
//! specific pattern wins, the canonical form of a path (its trailing
//! slash) is the one written and answered.

use super::super::lang::SiteLanguage;
use super::super::page::{Handler, Page};
use super::super::routing::{canonical, encode, matches, parts, segment_name, specificity};
use super::Pages;

/// A page found for a path: its handler, its language, its segments.
pub(crate) struct Found<'a, L: SiteLanguage> {
    pub(crate) page: &'a Page<L>,
    pub(crate) handler: &'a Handler<L>,
    pub(crate) lang: L,
    pub(crate) segments: Vec<(String, String)>,
}

impl<L: SiteLanguage> Pages<L> {
    /// The page and segments `path` reaches with `post` (or not), in a
    /// language; `Err(true)` when a page has the path but not the method.
    /// Of the pages whose pattern matches, the most specific wins
    /// ([`specificity`]); of two alike, the first added.
    pub(crate) fn find(&self, post: bool, path: &str) -> Result<Found<'_, L>, bool> {
        let parts = parts(path);
        let mut other_method = false;
        let mut best: Option<(Vec<bool>, Found<'_, L>)> = None;
        for page in &self.pages {
            for (at, written) in page.paths.iter().enumerate() {
                let Some(written) = written else { continue };
                let pattern = self.full(at, written);
                let Some(segments) = matches(&pattern, &parts) else {
                    continue;
                };
                if page.post != post {
                    other_method = true;
                    continue;
                }
                let Some(handler) = &page.handler else {
                    continue;
                };
                let rank = specificity(&pattern);
                if best.as_ref().is_some_and(|(seen, _)| *seen >= rank) {
                    continue;
                }
                let lang = L::ALL[at];
                let found = Found {
                    page,
                    handler,
                    lang,
                    segments,
                };
                best = Some((rank, found));
            }
        }
        best.map(|(_, found)| found).ok_or(other_method)
    }

    /// Where a `GET` of `path` is sent instead: its canonical form, when
    /// it is not and a page answers it (`/pain/seigle/` to `/pain/seigle`;
    /// `//pain/seigle`). `None`: answered as it is.
    pub(crate) fn moved(&self, path: &str) -> Option<String> {
        let good = canonical(&parts(path), self.slash);
        (good != path && self.find(false, &good).is_ok()).then_some(good)
    }

    /// The language of a path no page serves: its prefix's, else the
    /// master.
    pub(crate) fn lang_of(&self, path: &str) -> L {
        let mut best = (0, L::master());
        for (at, prefix) in self.prefixes.iter().enumerate() {
            let under = path == prefix || path.starts_with(&format!("{prefix}/"));
            if !prefix.is_empty() && under && prefix.len() > best.0 {
                best = (prefix.len(), L::ALL[at]);
            }
        }
        best.1
    }

    /// A page's path in a language's place: its prefix, then its path.
    pub(crate) fn full(&self, at: usize, path: &str) -> String {
        format!("{}/{path}", self.prefixes[at])
    }

    /// The URL of the page `name` in `lang`, its segments filled, in the
    /// site's trailing slash; `None` for a name, or a segment, it does
    /// not have.
    pub(crate) fn url(&self, lang: L, name: &str, segments: &[(&str, String)]) -> Option<String> {
        let page = self.pages.iter().find(|page| page.name == name)?;
        let path = self.full(lang.index(), page.paths[lang.index()].as_ref()?);
        let mut filled = Vec::new();
        for part in parts(&path) {
            match segment_name(part) {
                Some(segment) => {
                    let (_, value) = segments.iter().find(|(n, _)| *n == segment)?;
                    filled.push(encode(value));
                }
                None => filled.push(part.to_owned()),
            }
        }
        let filled: Vec<&str> = filled.iter().map(String::as_str).collect();
        Some(canonical(&filled, self.slash))
    }
}
