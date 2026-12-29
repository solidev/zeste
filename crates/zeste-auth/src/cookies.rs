//! Signing a browser in with cookies ([`Cookies`], `Auth::cookies`): the
//! tokens of a sign-in also set as `HttpOnly` cookies, the access token's
//! read by zeste for every request without an `Authorization` header, the
//! refresh token's by `token/refresh` and the sign-outs (its path is the
//! routes' prefix, `/auth`).
//!
//! An `HttpOnly` cookie is out of the page's JavaScript reach (what a
//! stolen script cannot read it cannot send elsewhere); `SameSite=Lax`
//! keeps the browser from sending it with another site's `POST`, and zeste
//! checks the origin of what the cookie authenticates
//! (`zeste::api::session`).

use zeste::api::session::{self, SessionCookie};
use zeste::api::{Answer, RouteCall};

/// The cookies a browser is signed in with: their names, `SameSite`,
/// `Secure`, the origins trusted besides the site's.
#[derive(Debug, Clone)]
pub struct Cookies {
    access: String,
    refresh: String,
    strict: bool,
    secure: bool,
    trusted: Vec<String>,
}

impl Default for Cookies {
    fn default() -> Cookies {
        Cookies::new()
    }
}

impl Cookies {
    /// `zeste_access` and `zeste_refresh`, `SameSite=Lax`, `Secure`.
    pub fn new() -> Cookies {
        Cookies {
            access: "zeste_access".to_owned(),
            refresh: "zeste_refresh".to_owned(),
            strict: false,
            secure: true,
            trusted: Vec::new(),
        }
    }

    /// Other names.
    pub fn names(mut self, access: &str, refresh: &str) -> Cookies {
        self.access = access.to_owned();
        self.refresh = refresh.to_owned();
        self
    }

    /// `SameSite=Strict`: not sent even when following a link from
    /// another site (a link to the site then arrives signed out).
    pub fn strict(mut self) -> Cookies {
        self.strict = true;
        self
    }

    /// Without `Secure`: sent over plain http (a development server). A
    /// browser keeps a `Secure` cookie only from https, `localhost` aside.
    pub fn insecure(mut self) -> Cookies {
        self.secure = false;
        self
    }

    /// An origin whose requests a cookie may authenticate, besides the
    /// site's own (`https://app.example.org`, a front end elsewhere).
    pub fn trusted_origin(mut self, origin: &str) -> Cookies {
        self.trusted.push(origin.trim_end_matches('/').to_owned());
        self
    }

    /// What zeste-api reads the access cookie with.
    pub(super) fn session(&self) -> SessionCookie {
        SessionCookie {
            access: self.access.clone(),
            trusted_origins: self.trusted.clone(),
        }
    }

    /// A route's call, its body given the refresh cookie when it has no
    /// refresh token (`token/refresh`, the sign-outs).
    pub(super) fn before(&self, mut call: RouteCall) -> RouteCall {
        let wants = ["/token/refresh", "/logout", "/logout/all"]
            .iter()
            .any(|end| call.request.path.trim_end_matches('/').ends_with(end));
        if !wants {
            return call;
        }
        let mut body: serde_json::Value =
            serde_json::from_slice(&call.request.body).unwrap_or_else(|_| serde_json::json!({}));
        let Some(object) = body.as_object_mut() else {
            return call;
        };
        if object.get("refresh").is_none()
            && let Some(token) = session::cookie(&call.request, &self.refresh)
        {
            object.insert("refresh".to_owned(), serde_json::json!(token));
            call.request.body = body.to_string().into_bytes();
        }
        call
    }

    /// A route's answer: a token pair set as cookies, a sign-out's
    /// cookies cleared.
    ///
    /// The refresh cookie's path is `{prefix}`, so a browser sends it to
    /// `token/refresh` and to the sign-outs alike. A cookie set at
    /// `{prefix}/token` (an earlier zeste's), which a browser never sends
    /// to `logout`, is expired each time cookies are set or cleared (it
    /// would otherwise be sent first to `token/refresh`).
    pub(super) fn after(
        &self,
        path: &str,
        prefix: &str,
        lives: (i64, i64),
        mut answer: Answer,
    ) -> Answer {
        let path = path.trim_end_matches('/');
        if path.ends_with("/logout") || path.ends_with("/logout/all") {
            if signs_out(answer.status) {
                self.clear(prefix, &mut answer);
            }
            return answer;
        }
        if answer.status != 200 {
            return answer;
        }
        let body: serde_json::Value = serde_json::from_slice(&answer.body).unwrap_or_default();
        if let Some(access) = body.get("access").and_then(|v| v.as_str()) {
            let cookie = self.cookie(&self.access, access, "/", lives.0);
            answer.headers.push(("set-cookie".to_owned(), cookie));
        }
        if let Some(refresh) = body.get("refresh").and_then(|v| v.as_str()) {
            let cookie = self.cookie(&self.refresh, refresh, &refresh_path(prefix), lives.1);
            answer.headers.push(("set-cookie".to_owned(), cookie));
            answer
                .headers
                .push(("set-cookie".to_owned(), self.old_refresh(prefix)));
        }
        answer
    }

    /// Both cookies cleared, and the refresh cookie an older zeste left.
    fn clear(&self, prefix: &str, answer: &mut Answer) {
        let cleared = [
            self.cookie(&self.access, "", "/", 0),
            self.cookie(&self.refresh, "", &refresh_path(prefix), 0),
            self.old_refresh(prefix),
        ];
        for cookie in cleared {
            answer.headers.push(("set-cookie".to_owned(), cookie));
        }
    }

    /// The refresh cookie at `{prefix}/token`, where an earlier zeste set
    /// it, expired.
    fn old_refresh(&self, prefix: &str) -> String {
        self.cookie(&self.refresh, "", &format!("{prefix}/token"), 0)
    }

    /// One `Set-Cookie`: `HttpOnly`, its `SameSite`, `Secure` unless said,
    /// its life in seconds (`0`: cleared).
    fn cookie(&self, name: &str, value: &str, path: &str, seconds: i64) -> String {
        let same_site = if self.strict { "Strict" } else { "Lax" };
        let secure = if self.secure { "; Secure" } else { "" };
        format!(
            "{name}={value}; Path={path}; Max-Age={seconds}; HttpOnly; SameSite={same_site}{secure}"
        )
    }
}

/// The refresh cookie's path: every route of zeste-auth (`/` when they
/// have no prefix).
fn refresh_path(prefix: &str) -> String {
    match prefix {
        "" => "/".to_owned(),
        prefix => prefix.to_owned(),
    }
}

/// Whether a sign-out's answer clears the browser's cookies: when it
/// signed out (`200`), and when it could not because the refresh token
/// was missing, wrong or already refused (`400`, `401`): the browser is
/// signed out either way. Not on a `403` (the origin check refused a
/// request from elsewhere) nor on the server's own error.
fn signs_out(status: u16) -> bool {
    matches!(status, 200 | 400 | 401)
}
