//! A browser's form posted to the sign-in or sign-out routes (an HTML
//! page's `<form method="post" action="/auth/token">`): answered with a
//! `303` to a page rather than JSON, its cookies set. Signed in: to the
//! form's `next` (a path of the site), else `/`. Refused: back to the
//! page the form was on, `failed=1` added to its query, so that it shows
//! why. Only with cookies on: a form has no other way to keep the tokens.

use zeste::api::params::RawParams as _;
use zeste::api::{Answer, Request};

/// What a form posted to a route says of where to go after it.
pub(crate) struct Browser {
    /// Where to go once signed in (or out).
    next: String,
    /// The page the form was on, where a refusal goes back.
    back: String,
}

impl Browser {
    /// A form's, when the request is one (urlencoded); `None` for a
    /// client of the API.
    pub(crate) fn of(request: &Request) -> Option<Browser> {
        let form = request
            .header("content-type")
            .is_some_and(|t| t.starts_with("application/x-www-form-urlencoded"));
        if !form {
            return None;
        }
        let body = std::str::from_utf8(&request.body).unwrap_or_default();
        let next = zeste::api::QueryParams::parse(body)
            .pairs()
            .into_iter()
            .find(|(name, _)| name == "next")
            .map(|(_, value)| value)
            .filter(|path| local(path))
            .unwrap_or_else(|| "/".to_owned());
        let back = request
            .header("referer")
            .and_then(referer_path)
            .unwrap_or_else(|| "/".to_owned());
        Some(Browser { next, back })
    }

    /// The route's answer, made a redirection: its cookies kept.
    pub(crate) fn answer(self, answer: Answer) -> Answer {
        let to = match answer.status {
            200 => self.next,
            _ => {
                let join = if self.back.contains('?') { '&' } else { '?' };
                format!("{}{join}failed=1", self.back)
            }
        };
        let mut redirected = Answer::new(303);
        redirected.headers = answer
            .headers
            .into_iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
            .collect();
        redirected.set_header("location", to);
        redirected
    }
}

/// A route's answer to a page's form made a redirection; a client's of
/// the API as it is.
pub(crate) fn answered(browser: Option<Browser>, answer: Answer) -> Answer {
    match browser {
        Some(browser) => browser.answer(answer),
        None => answer,
    }
}

/// A path of this site: `/…`, not `//other.example/…` nor a scheme.
fn local(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with("//") && !path.contains('\\')
}

/// The path and query of a `Referer` (`https://site.example/connexion?next=%2F`).
fn referer_path(referer: &str) -> Option<String> {
    let after_scheme = referer.split_once("://").map_or(referer, |(_, rest)| rest);
    let path = &after_scheme[after_scheme.find('/')?..];
    local(path).then(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_referer_s_path() {
        assert_eq!(
            super::referer_path("https://a.example/connexion?next=%2F").as_deref(),
            Some("/connexion?next=%2F")
        );
        assert_eq!(super::referer_path("https://a.example"), None);
        assert!(!super::local("//evil.example/"));
    }
}
