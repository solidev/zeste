//! Pages built apart and put in a site: Django's `include()` and
//! `app_name`. A crate's pages are a `Pages` of their own, built in that
//! crate; the application includes them under a path, their names under
//! a prefix (`blog:post`).

use super::super::lang::SiteLanguage;
use super::Pages;

impl<L: SiteLanguage> Pages<L> {
    /// The pages of `pages` in this site, under `prefix` both in their
    /// paths and in their names: `include("blog", blog())` serves the
    /// page `post` of `blog()` (`{slug}`) at `/blog/{slug}`, named
    /// `blog:post` (`page.url("blog:post", ..)`). Only its pages are
    /// taken: its error pages, its origin, its sign-in page and its other
    /// settings are the site's (`zeste check` says so when it has its own).
    pub fn include(self, prefix: &str, pages: Pages<L>) -> Pages<L> {
        self.include_as(prefix, prefix, pages)
    }

    /// The pages of `pages` in this site as they are: their paths and
    /// names unchanged. An application's site made of its domains' pages
    /// (`Pages::new().merge(catalog_pages::pages())`).
    pub fn merge(self, pages: Pages<L>) -> Pages<L> {
        self.include_as("", "", pages)
    }

    /// The same, its names under `name` and its paths under `path`
    /// (`include_as("blog", "journal", blog())`: `/journal/{slug}`,
    /// named `blog:post`; `path` `""` for the site's root).
    pub fn include_as(mut self, name: &str, path: &str, pages: Pages<L>) -> Pages<L> {
        let name = name.trim_matches(':');
        let path = path.trim_matches('/');
        let which = match name.is_empty() {
            true => "the pages merged".to_owned(),
            false => format!("the pages included as `{name}`"),
        };
        if !pages.status_pages.is_empty() || pages.error.is_some() {
            self.included.push(format!(
                "{which} have error pages of their own: the site's are \
                 answered; give them to the site (`Pages::not_found`, `Pages::error`)"
            ));
        }
        let own = pages.own_settings();
        if !own.is_empty() {
            self.included.push(format!(
                "{which} have settings of their own ({}): the site's are followed; give them \
                 to the site",
                own.join(", ")
            ));
        }
        for mut page in pages.pages {
            if !name.is_empty() {
                page.name = Box::leak(format!("{name}:{}", page.name).into_boxed_str());
            }
            for written in page.paths.iter_mut().flatten() {
                *written = join(path, written);
            }
            self.pages.push(page);
        }
        // By the site's names, as a crate of mails writes them.
        self.links.extend(pages.links);
        self.included.extend(pages.included);
        self.warned.extend(pages.warned);
        self
    }

    /// What was said of these pages that only a site says: the methods
    /// called, `origin` or `sign_in`.
    fn own_settings(&self) -> Vec<&'static str> {
        let new = Pages::<L>::new();
        [
            (self.origin.is_some(), "`Pages::origin`"),
            (self.sign_in.is_some(), "`Pages::sign_in`"),
            (self.prefixes != new.prefixes, "`Pages::prefix`"),
            (self.slash != new.slash, "`Pages::trailing_slash`"),
            (!self.json_under.is_empty(), "`Pages::json_under`"),
            (self.json_detail.is_some(), "`Pages::json_detail`"),
        ]
        .into_iter()
        .filter_map(|(said, method)| said.then_some(method))
        .collect()
    }
}

/// `path` then `written`, without a slash too many: `("blog", "")` is
/// `blog`, `("", "{slug}")` is `{slug}`.
fn join(path: &str, written: &str) -> String {
    let written = written.trim_matches('/');
    match (path.is_empty(), written.is_empty()) {
        (true, _) => written.to_owned(),
        (false, true) => path.to_owned(),
        (false, false) => format!("{path}/{written}"),
    }
}
