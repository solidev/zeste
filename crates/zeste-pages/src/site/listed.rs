//! The site's pages as `zeste routes` lists them, and the pages an
//! application's route hides (its API's, its plugins'): served first,
//! they leave the page unreached.

use super::super::lang::SiteLanguage;
use super::super::routing::{canonical, overlap, parts};
use super::Pages;
use zeste::api::ListedRoute;

impl<L: SiteLanguage> Pages<L> {
    /// Each page in each language: its method, its path as the site
    /// writes it, its name and how it is kept.
    pub(super) fn listed(&self) -> Vec<ListedRoute> {
        let mut out: Vec<ListedRoute> = self.root_listed().into_iter().collect();
        for page in &self.pages {
            for (at, written) in page.paths.iter().enumerate() {
                let Some(written) = written else { continue };
                let path = canonical(&parts(&self.full(at, written)), self.slash);
                out.push(ListedRoute {
                    method: if page.post { "POST" } else { "GET" },
                    path,
                    by: describe(page, L::ALL[at]),
                });
            }
        }
        out
    }

    /// The pages whose path a route of `app` takes (any method: the
    /// router answers it, a 405 at worst), each a sentence.
    pub(super) fn hidden(&self, app: &zeste::Application) -> Vec<String> {
        let routes = app.route_table();
        let mut out = Vec::new();
        for page in &self.pages {
            for (at, written) in page.paths.iter().enumerate() {
                let Some(written) = written else { continue };
                let path = self.full(at, written);
                let Some((_, route, by)) = routes.iter().find(|(_, r, _)| overlap(&path, r)) else {
                    continue;
                };
                out.push(format!(
                    "the page `{}` (`{}`) is not reached where `{route}` matches: {by} is served \
                     first; give the page another path",
                    page.name,
                    canonical(&parts(&path), self.slash)
                ));
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

/// What `zeste routes` says of a page: its name, its language on a site of
/// several, kept or personal.
fn describe<L: SiteLanguage>(page: &super::super::page::Page<L>, lang: L) -> String {
    let mut out = format!("the page `{}`", page.name);
    if L::ALL.len() > 1 {
        out.push_str(&format!(" ({})", lang.code()));
    }
    let allowed = page.allowed_to();
    if !allowed.is_empty() {
        out.push_str(&format!(", {allowed}"));
    }
    if page.personal {
        out.push_str(", personal");
    } else if let Some(ttl) = page.cached {
        out.push_str(&format!(", kept {} s", ttl.as_secs()));
    }
    out
}
