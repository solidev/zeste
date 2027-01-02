//! A browser signed in by a cookie (zeste-auth's `Cookies`): the access
//! token read from its cookie when a request has no `Authorization`
//! header, and the CSRF check of such a request that may change
//! something: it must come from the site.
//!
//! A header cannot be set by another site's page; a cookie is sent by the
//! browser whoever asks. So a request the cookie authenticates, other than
//! `GET`, `HEAD` and `OPTIONS`, must say it comes from the site: its
//! `Origin` (else its `Referer`) is the request's own host, or one of the
//! trusted origins. `SameSite=Lax` already keeps the browser from sending
//! the cookie with another site's `POST`; this is the second lock, as
//! Django's `CsrfViewMiddleware` checks the origin.

mod renewal;

pub(crate) use renewal::renewed;
pub use renewal::{Outcome, Renewal, Renewals, sign_out};

use crate::call::Request;
use crate::error::ApiError;
use crate::plugin::Services;

/// The session's cookie: what zeste-auth's `Cookies` gives the
/// application, a service the requests read.
#[derive(Debug, Clone)]
pub struct SessionCookie {
    /// The access token's cookie: `zeste_access`.
    pub access: String,
    /// Origins a cookie's request may come from besides the site's own
    /// (`https://app.example.org`).
    pub trusted_origins: Vec<String>,
}

/// The request's credentials: its `Authorization` header, else its access
/// cookie as a bearer token; and whether they came from the cookie.
pub fn credentials(services: &Services, request: &Request) -> (Option<String>, bool) {
    if let Some(header) = request.header("authorization") {
        return (Some(header.to_owned()), false);
    }
    let Some(session) = services.get::<SessionCookie>() else {
        return (None, false);
    };
    match cookie(request, &session.access) {
        Some(token) if !token.is_empty() => (Some(format!("Bearer {token}")), true),
        _ => (None, false),
    }
}

impl crate::auth::AppState {
    /// The context of a plugin's route on the primary: its user by the
    /// `Authorization` header, else by the session's cookie (a request
    /// that may change something checked to come from the site).
    pub async fn ctx_of(&self, request: &Request) -> Result<crate::auth::Ctx, ApiError> {
        let (authorization, by_cookie) = credentials(&self.services, request);
        check_origin(&self.services, request, by_cookie)?;
        self.enter(crate::auth::Incoming {
            authorization: authorization.as_deref(),
            // zeste's own routes and a plugin's read the primary, as before.
            writes: true,
            position: None,
            target: Some(crate::scope::Target::of(request)),
        })
        .await
    }
}

/// The value of the cookie `name` of the request.
pub fn cookie<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .filter(|(n, _)| n == "cookie")
        .flat_map(|(_, value)| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v)
}

/// A request authenticated by its cookie that may change something comes
/// from the site, or a 403.
pub fn check_origin(
    services: &Services,
    request: &Request,
    by_cookie: bool,
) -> Result<(), ApiError> {
    let safe = matches!(
        request.method.to_ascii_uppercase().as_str(),
        "GET" | "HEAD" | "OPTIONS"
    );
    if !by_cookie || safe {
        return Ok(());
    }
    let origin = request
        .header("origin")
        .map(str::to_owned)
        .or_else(|| request.header("referer").and_then(origin_of));
    let host = request.header("host").unwrap_or_default();
    let trusted = services
        .get::<SessionCookie>()
        .map(|s| s.trusted_origins.clone())
        .unwrap_or_default();
    let from_site = origin.as_deref().is_some_and(|origin| {
        trusted.iter().any(|t| t.trim_end_matches('/') == origin)
            || origin
                .split_once("://")
                .is_some_and(|(_, rest)| !host.is_empty() && rest == host)
    });
    if from_site {
        return Ok(());
    }
    use zeste_query::translate::Translate;
    let lang = crate::langs::Chosen::of_request(services, request);
    let origin = origin.unwrap_or_else(|| "nowhere said (no Origin, no Referer)".to_owned());
    let detail = crate::Msg::Csrf { origin }.text(&lang);
    Err(ApiError::Response(
        403,
        serde_json::json!({ "detail": detail }),
    ))
}

/// `https://example.org` of `https://example.org/page?x`.
fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split('/').next()?;
    Some(format!("{scheme}://{host}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(method: &str, headers: &[(&str, &str)]) -> Request {
        Request {
            method: method.to_owned(),
            headers: headers
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
            ..Request::default()
        }
    }

    fn services() -> Services {
        let mut services = Services::default();
        services.insert(SessionCookie {
            access: "zeste_access".to_owned(),
            trusted_origins: vec!["https://app.example.org".to_owned()],
        });
        services
    }

    #[test]
    fn the_cookie_is_a_bearer_when_no_header_is() {
        let services = services();
        let cookie = request("GET", &[("cookie", "theme=dark; zeste_access=abc.def")]);
        assert_eq!(
            credentials(&services, &cookie),
            (Some("Bearer abc.def".to_owned()), true)
        );
        let both = request(
            "GET",
            &[("authorization", "Bearer x"), ("cookie", "zeste_access=y")],
        );
        assert_eq!(
            credentials(&services, &both),
            (Some("Bearer x".to_owned()), false)
        );
        assert_eq!(credentials(&Services::default(), &cookie), (None, false));
    }

    #[test]
    fn a_cookies_post_comes_from_the_site() {
        let services = services();
        let site = [
            ("host", "shop.example.org"),
            ("origin", "https://shop.example.org"),
        ];
        assert!(check_origin(&services, &request("POST", &site), true).is_ok());
        let trusted = [
            ("host", "api.example.org"),
            ("origin", "https://app.example.org"),
        ];
        assert!(check_origin(&services, &request("POST", &trusted), true).is_ok());
        let referer = [
            ("host", "shop.example.org"),
            ("referer", "https://shop.example.org/basket"),
        ];
        assert!(check_origin(&services, &request("POST", &referer), true).is_ok());
        let other = [
            ("host", "shop.example.org"),
            ("origin", "https://evil.example"),
        ];
        let refused = check_origin(&services, &request("POST", &other), true).unwrap_err();
        assert_eq!(refused.status(), 403);
        assert!(
            refused.body()["detail"]
                .as_str()
                .unwrap()
                .contains("https://evil.example")
        );
        assert!(check_origin(&services, &request("POST", &[("host", "a")]), true).is_err());
        // A safe method, or a header's credentials: not checked.
        assert!(check_origin(&services, &request("GET", &other), true).is_ok());
        assert!(check_origin(&services, &request("POST", &other), false).is_ok());
    }
}
