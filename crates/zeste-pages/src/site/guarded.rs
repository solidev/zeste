//! The site's sign-in page, and what `zeste check` says of its pages'
//! rules and throttles.

use super::super::lang::SiteLanguage;
use super::Pages;

impl<L: SiteLanguage> Pages<L> {
    /// The page an anonymous reader is sent to when a page's rules
    /// ([`Page::allow`](super::super::Page::allow)) refuse them, the path
    /// asked for in `?next=` (Django's `LOGIN_URL`); without it, the 401
    /// page. A name no page has is said by `zeste check`.
    pub fn sign_in(mut self, page: &'static str) -> Pages<L> {
        self.sign_in = Some(page);
        self
    }

    /// The sign-in page that is not a page, the throttles that do not read.
    pub(super) fn guard_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(name) = self.sign_in
            && !self.pages.iter().any(|page| page.name == name)
        {
            out.push(format!(
                "the site's sign-in page `{name}` is not a page: `Pages::sign_in` names one \
                 of the site's pages"
            ));
        }
        for page in &self.pages {
            if let Some(Err(why)) = &page.throttle {
                out.push(format!(
                    "the page `{}` is throttled at a rate that does not read: {why}",
                    page.name
                ));
            }
        }
        out
    }

    /// The pages the rules of the set `S` name that it does not have.
    pub(crate) fn rule_problems<S: crate::PageSet<Lang = L>>(&mut self) {
        for name in S::RULE_PAGES {
            let full = format!("{}:{name}", S::NAME);
            if !self.pages.iter().any(|page| page.name == full) {
                self.included.push(format!(
                    "a rule of the page set `{}` names `{name}`: it has no such page",
                    S::NAME
                ));
            }
        }
    }
}
