//! The language chosen on the site: a link that says so
//! (`/fr/talc?set-lang`, what [`PageCall::switch_url`] writes), and the
//! cookie that keeps it for `/` (`root.rs`), the only path that reads it.
//!
//! [`PageCall::switch_url`]: super::super::call::PageCall::switch_url

use zeste::api::{Answer, Request, session};

use super::super::html::Html;
use super::super::lang::SiteLanguage;
use super::Pages;

/// The parameter of a link that chooses its page's language. Its value is
/// not read: the language is the URL's.
pub(crate) const CHOOSES: &str = "set-lang";

/// The cookie that keeps it.
const COOKIE: &str = "zeste_lang";

/// How long, in seconds: a year.
const KEPT: u32 = 365 * 24 * 3600;

/// The language a request's cookie says, as it is written.
pub(super) fn of(request: &Request) -> Option<&str> {
    session::cookie(request, COOKIE)
}

impl<L: SiteLanguage> Pages<L> {
    /// The answer of a page's `GET` that chooses its language: a 302 to
    /// the same URL without the parameter, the cookie set. `None` for
    /// any other request, and on a site whose `/` is a page.
    ///
    /// Answered before the page and what is kept of it: a page in a cache
    /// never has a cookie.
    pub(crate) fn chosen(&self, request: &Request) -> Option<Answer> {
        let query = without_choice(&request.query)?;
        if !self.sends_from_root() {
            return None;
        }
        let lang = self.find(false, &request.path).ok()?.lang;
        if prefetched(request) {
            // Not a choice yet. Refused, not answered: the browser asks
            // again when the link is followed.
            let mut refused = Answer::new(403);
            refused.set_header("cache-control", "no-store");
            return Some(refused);
        }
        let to = match query.is_empty() {
            true => request.path.clone(),
            false => format!("{}?{query}", request.path),
        };
        let mut answer = Html::redirect(&to).into_answer();
        let cookie = format!(
            "{COOKIE}={}; Path=/; Max-Age={KEPT}; SameSite=Lax; HttpOnly",
            lang.code()
        );
        answer.set_header("set-cookie", cookie);
        answer.set_header("cache-control", "private, no-store");
        Some(answer)
    }
}

/// `query` without the parameter that chooses, the others as they are
/// written; `None` when it is not there.
fn without_choice(query: &str) -> Option<String> {
    let chooses = |pair: &&str| pair.split('=').next() == Some(CHOOSES);
    let (choice, others): (Vec<&str>, Vec<&str>) = query.split('&').partition(chooses);
    (!choice.is_empty()).then(|| others.join("&"))
}

/// A page the browser loads before its link is followed.
fn prefetched(request: &Request) -> bool {
    ["sec-purpose", "purpose"].iter().any(|name| {
        let purpose = request.header(name);
        purpose.is_some_and(|purpose| purpose.contains("prefetch"))
    })
}

#[cfg(test)]
mod tests {
    use super::without_choice;

    #[test]
    fn the_other_parameters_stay() {
        assert_eq!(without_choice("set-lang"), Some(String::new()));
        let query = without_choice("q=a%20b&set-lang=1&page=2");
        assert_eq!(query.as_deref(), Some("q=a%20b&page=2"));
        assert_eq!(without_choice("q=set-lang"), None);
        assert_eq!(without_choice(""), None);
    }
}
