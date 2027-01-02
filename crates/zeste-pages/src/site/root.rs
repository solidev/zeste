//! `/` on a site whose languages all have a prefix: no page is there, so
//! it sends each visitor to the home of their language.
//!
//! In order: the language chosen on the site (a cookie, `chosen.rs`),
//! the user's (`Application::user_language`), the browser's
//! (`Accept-Language`), the master. Only `/` reads any of them: a page's
//! URL says its language.

use zeste::api::langs::{RequestLanguages, choose};
use zeste::api::{Answer, Ctx, ListedRoute, Request};

use super::super::html::Html;
use super::super::lang::SiteLanguage;
use super::super::routing::{canonical, parts};
use super::Pages;
use super::chosen;

impl<L: SiteLanguage> Pages<L> {
    /// Does `/` send to a language's home? On a site of several, all with
    /// a prefix, one at least with a home (the page of path `""`).
    pub(crate) fn sends_from_root(&self) -> bool {
        self.rootless() && !self.homes().is_empty()
    }

    /// Several languages, and none at the root.
    fn rootless(&self) -> bool {
        L::ALL.len() > 1 && self.prefixes.iter().all(|prefix| !prefix.is_empty())
    }

    /// The languages that have a home, the master first.
    fn homes(&self) -> Vec<L> {
        let home = |at: usize| {
            let mut gets = self.pages.iter().filter(|page| !page.post);
            gets.any(|page| page.paths[at].as_deref() == Some(""))
        };
        L::ALL
            .iter()
            .copied()
            .filter(|lang| home(lang.index()))
            .collect()
    }

    /// The URL of `lang`'s home.
    pub(crate) fn home(&self, lang: L) -> String {
        canonical(&parts(&self.full(lang.index(), "")), self.slash)
    }

    /// The answer of `/`: a 302 to the home of the visitor's language;
    /// `None` for another path, or a site that serves `/`.
    pub(crate) fn root(&self, ctx: &Ctx, request: &Request) -> Option<Answer> {
        if !parts(&request.path).is_empty() || !self.rootless() {
            return None;
        }
        let homes = self.homes();
        let codes: Vec<&str> = homes.iter().map(|lang| lang.code()).collect();
        let languages = ctx.service::<RequestLanguages>();
        let user = languages
            .and_then(|languages| languages.user.as_ref())
            .zip(ctx.user.as_ref())
            .and_then(|(language_of, user)| language_of(user));
        let order = choose(
            &codes,
            chosen::of(request),
            user.as_deref(),
            request.header("accept-language"),
        );
        let lang = homes.get(*order.first()?)?;
        let mut answer = Html::redirect(&self.home(*lang)).into_answer();
        answer.set_header("vary", "Cookie, Authorization, Accept-Language");
        answer.set_header("cache-control", "private, no-cache");
        Some(answer)
    }

    /// `/` as `zeste routes` lists it, when it sends to a home.
    pub(super) fn root_listed(&self) -> Option<ListedRoute> {
        self.sends_from_root().then(|| ListedRoute {
            method: "GET",
            path: "/".to_owned(),
            by: "to the home of the visitor's language".to_owned(),
        })
    }

    /// What `zeste check` warns of: nothing answers `/`, neither a route of
    /// `app` nor a home to send to.
    pub(super) fn root_warning(&self, app: &zeste::Application) -> Option<String> {
        if !self.rootless() || self.sends_from_root() {
            return None;
        }
        let served = app.route_table().iter().any(|(_, path, _)| path == "/");
        (!served).then(|| {
            "nothing answers `/`: every language of the site has a prefix, and none has a home \
             (a page of path `\"\"`) to send a visitor to"
                .to_owned()
        })
    }
}
