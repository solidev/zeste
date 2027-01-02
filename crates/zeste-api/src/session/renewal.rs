//! A browser kept signed in: a plugin's [`Renewal`] (zeste-auth's, from
//! its refresh cookie) gives a request whose access cookie has expired a
//! new one, before the request is served; its answer sets the cookie.
//!
//! The request itself is given the new cookie ([`renewed`]): what reads
//! its credentials then (a page, a resource, the throttle) finds them as
//! if the browser had sent them.

use std::sync::Arc;

use zeste_db::Db;

use super::{SessionCookie, cookie};
use crate::auth::{AppState, BoxFuture};
use crate::call::{Answer, Request};

/// What renews a browser's session.
pub trait Renewal: Send + Sync + 'static {
    /// What becomes of the session of `request`, which has no
    /// `Authorization` header; `db` is the primary.
    fn renew<'a>(&'a self, db: &'a Db, request: &'a Request) -> BoxFuture<'a, Outcome>;

    /// The `Set-Cookie`s that sign the browser out.
    fn cleared(&self) -> Vec<String>;
}

/// The application's [`Renewal`], a service.
#[derive(Clone)]
pub struct Renewals(pub Arc<dyn Renewal>);

/// What [`Renewal::renew`] says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The request as it is: its access token still valid, or nothing to
    /// renew it with.
    Kept,
    /// A new access token, and the `Set-Cookie`s that keep it.
    Renewed {
        /// The access token.
        access: String,
        /// The answer's `Set-Cookie`s.
        cookies: Vec<String>,
    },
    /// The session has ended (signed out elsewhere, the account
    /// inactive): the browser's cookies are cleared.
    Ended,
}

/// The `Set-Cookie`s an answer owes the browser.
#[derive(Debug, Default)]
pub(crate) struct Owed(Vec<String>);

/// `request` with its session renewed when it needs it, and the cookies
/// its answer sets.
pub(crate) async fn renewed(state: &AppState, mut request: Request) -> (Request, Owed) {
    if request.header("authorization").is_some() || request.header("cookie").is_none() {
        return (request, Owed::default());
    }
    let services = &state.services;
    let (Some(session), Some(renewals)) =
        (services.get::<SessionCookie>(), services.get::<Renewals>())
    else {
        return (request, Owed::default());
    };
    match renewals.0.renew(&state.db, &request).await {
        Outcome::Kept => (request, Owed::default()),
        Outcome::Renewed { access, cookies } => {
            give(&mut request, &session.access, &access);
            (request, Owed(cookies))
        }
        Outcome::Ended => (request, Owed(renewals.0.cleared())),
    }
}

/// `answer` signs the browser out: a page asked with cookies that are
/// refused. Nothing without a [`Renewal`].
pub fn sign_out(state: &AppState, answer: &mut Answer) {
    if let Some(renewals) = state.services.get::<Renewals>() {
        Owed(renewals.0.cleared()).set_on(answer);
    }
}

impl Owed {
    /// Sets the cookies on `answer`, but those it sets itself (a sign-in,
    /// a sign-out); it is then this browser's alone: no cache keeps it.
    pub(crate) fn set_on(self, answer: &mut Answer) {
        let own: Vec<String> = answer
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, line)| name_of(line).to_owned())
            .collect();
        let mut some = false;
        for line in self.0 {
            if !own.iter().any(|name| name == name_of(&line)) {
                answer.headers.push(("set-cookie".to_owned(), line));
                some = true;
            }
        }
        if some {
            answer.set_header("cache-control", "private, no-store");
        }
    }
}

/// The name of a `Set-Cookie`'s cookie.
fn name_of(line: &str) -> &str {
    line.split('=').next().unwrap_or_default().trim()
}

/// Gives `request` the cookie `name`, in place of the one it has.
fn give(request: &mut Request, name: &str, value: &str) {
    if cookie(request, name).is_some() {
        for (_, line) in request.headers.iter_mut().filter(|(n, _)| n == "cookie") {
            let others = line.split(';').map(str::trim);
            let others: Vec<&str> = others
                .filter(|pair| pair.split('=').next() != Some(name))
                .collect();
            *line = others.join("; ");
        }
    }
    let pair = format!("{name}={value}");
    request.headers.push(("cookie".to_owned(), pair));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_given_its_new_cookie() {
        let mut request = Request {
            headers: vec![("cookie".to_owned(), "a=1; access=old; b=2".to_owned())],
            ..Request::default()
        };
        give(&mut request, "access", "new");
        assert_eq!(cookie(&request, "access"), Some("new"));
        assert_eq!(cookie(&request, "a"), Some("1"));
        assert_eq!(cookie(&request, "b"), Some("2"));
    }

    #[test]
    fn an_answer_s_own_cookies_win() {
        let mut answer = Answer::new(200);
        answer.set_header("cache-control", "public");
        Owed::default().set_on(&mut answer);
        assert_eq!(answer.header("cache-control"), Some("public"));
        answer.set_header("set-cookie", "access=signed-in; Path=/");
        let owed = ["access=renewed; Path=/", "refresh=; Max-Age=0"];
        Owed(owed.map(str::to_owned).to_vec()).set_on(&mut answer);
        let set: Vec<&str> = answer
            .headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .map(|(_, line)| line.as_str())
            .collect();
        assert_eq!(set, ["access=signed-in; Path=/", "refresh=; Max-Age=0"]);
        assert_eq!(answer.header("cache-control"), Some("private, no-store"));
    }
}
