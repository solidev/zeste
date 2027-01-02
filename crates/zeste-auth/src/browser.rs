//! A browser's form posted to the plugin's routes (an HTML page's `<form
//! method="post" action="/auth/token">`): answered with a `303` to a page
//! rather than JSON, its cookies set. Done: to the form's `next` (a path
//! of the site), else `/`. Refused: back to the page the form was on, its
//! query saying why ([`refusal`]). Only with cookies on: a form has no
//! other way to keep the tokens.
//!
//! A form that says it comes from another site is refused (403): it would
//! sign the reader in to an account that is not theirs.

use serde_json::Value;
use zeste::api::params::RawParams as _;
use zeste::api::{Answer, Request, RouteCall};

/// The parameters a refusal writes in the page's query, those of the
/// refusal before removed.
const SAID: [&str; 3] = ["failed", "wait", "fields"];

/// What a form posted to a route says of where to go after it.
pub(crate) struct Browser {
    /// Where to go once it is done.
    next: String,
    /// The page the form was on, where a refusal goes back.
    back: String,
}

impl Browser {
    /// A form's, when the request is one (urlencoded); `None` for a
    /// client of the API; the `403` of a form from another site.
    pub(crate) fn of(call: &RouteCall) -> Result<Option<Browser>, Answer> {
        let request = &call.request;
        if !is_form(request) {
            return Ok(None);
        }
        // Neither header: an old browser, let through as before.
        let says = |name| request.header(name).is_some();
        if says("origin") || says("referer") {
            zeste::api::session::check_origin(&call.state.services, request, true)
                .map_err(|error| Answer::error_in(&error, &crate::lang::current()))?;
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
        Ok(Some(Browser { next, back }))
    }

    /// The route's answer, made a redirection: its cookies kept.
    pub(crate) fn answer(self, answer: Answer) -> Answer {
        let to = match answer.status {
            200..=299 => self.next,
            _ => said(&self.back, &refusal(&answer)),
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

/// A form without files.
pub(crate) fn is_form(request: &Request) -> bool {
    request
        .header("content-type")
        .is_some_and(|t| t.starts_with("application/x-www-form-urlencoded"))
}

/// Why `answer` refuses, as the page's query says it: `failed=throttled`
/// with `wait` (seconds), `failed=invalid` with `fields` (their names),
/// `failed=error` (the server's), `failed=unconfirmed` (an address to
/// confirm first, the password right), else `failed=1` (a wrong name,
/// password, code or token).
fn refusal(answer: &Answer) -> String {
    let body: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    match answer.status {
        429 => format!(
            "failed=throttled&wait={}",
            answer.header("retry-after").unwrap_or("1")
        ),
        500.. => "failed=error".to_owned(),
        400 => match refused_fields(&body) {
            fields if fields.is_empty() => "failed=1".to_owned(),
            fields => format!("failed=invalid&fields={}", fields.join(",")),
        },
        _ if body["code"] == "not_confirmed" => "failed=unconfirmed".to_owned(),
        _ => "failed=1".to_owned(),
    }
}

/// The fields a `400` names, in alphabetical order: each with the list of
/// its messages, or those of the fields it holds.
fn refused_fields(body: &Value) -> Vec<&str> {
    let fields = body.as_object().into_iter().flatten();
    let mut names: Vec<&str> = fields
        .filter(|(_, messages)| messages.is_array() || messages.is_object())
        .map(|(name, _)| name.as_str())
        .collect();
    names.sort_unstable();
    names
}

/// The page `back`, `why` in its query in place of the refusal before.
fn said(back: &str, why: &str) -> String {
    let (path, query) = back.split_once('?').unwrap_or((back, ""));
    let kept = query.split('&').filter(|pair| {
        let name = pair.split('=').next().unwrap_or_default();
        !pair.is_empty() && !SAID.contains(&name)
    });
    let query: Vec<&str> = kept.chain([why]).collect();
    format!("{path}?{}", query.join("&"))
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
    use serde_json::json;

    #[test]
    fn a_referer_s_path() {
        assert_eq!(
            super::referer_path("https://a.example/connexion?next=%2F").as_deref(),
            Some("/connexion?next=%2F")
        );
        assert_eq!(super::referer_path("https://a.example"), None);
        assert!(!super::local("//evil.example/"));
    }

    #[test]
    fn a_refusal_replaces_the_one_before() {
        let back = "/connexion?next=%2Fa&failed=throttled&wait=42&fields=x";
        assert_eq!(
            super::said(back, "failed=1"),
            "/connexion?next=%2Fa&failed=1"
        );
        assert_eq!(super::said("/connexion", "failed=1"), "/connexion?failed=1");
    }

    #[test]
    fn a_refusal_says_why() {
        let of = |status, body| super::refusal(&zeste::api::Answer::value(status, &body));
        assert_eq!(of(401, json!({ "detail": "no" })), "failed=1");
        assert_eq!(of(400, json!({ "success": false })), "failed=1");
        assert_eq!(of(500, json!({ "detail": "no" })), "failed=error");
        assert_eq!(
            of(400, json!({ "password": ["short"], "email": ["taken"] })),
            "failed=invalid&fields=email,password"
        );
        let mut throttled = zeste::api::Answer::value(429, &json!({ "detail": "wait" }));
        throttled.set_header("retry-after", "42".to_owned());
        assert_eq!(super::refusal(&throttled), "failed=throttled&wait=42");
    }
}
