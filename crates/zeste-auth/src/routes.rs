//! The plugin's routes: [`Routes::mount`](super::Routes) mounts the
//! handlers of the parts the application keeps, each a method of `Routes`
//! that reads its body (`body`, `required`), counts the attempt
//! (`limited`), and answers in simplejwt's and dj-rest-auth's words (the
//! answers they share are here). The handlers, by part:
//!
//! - `sign_in.rs`: the tokens, by a password; their refresh; signing out;
//! - `profile.rs`: `/me`, a new address confirmed, the password changed;
//! - `signup.rs`: a new account, inactive until its mailed token comes
//!   back;
//! - `reset.rs`: a password reset, or a reactivation, by a mailed token;
//! - `codes.rs`: sign-in codes sent by mail;
//! - `mails.rs`: the plugin's mails, which all but `sign_in.rs` send;
//! - `api_tokens.rs`: personal API tokens, listed, made, revoked.

mod api_tokens;
mod codes;
mod mails;
mod profile;
mod reset;
mod sign_in;
pub(crate) mod signup;

use crate::messages::AuthMsg;
use std::net::IpAddr;
use std::sync::Arc;
use zeste::query::translate::Translate as _;

use serde_json::{Map, Value, json};
use zeste::__private::RawParams as _;
use zeste::api::throttle::{Counted, Throttling, Verdict};
use zeste::api::{Answer, ApiError, Ctx, Request, Route, RouteCall, Setup};

use super::links::Kind;
use super::openapi::describe;
use super::{AuthUser, Config, Routes};

impl<U: AuthUser> Routes<U> {
    /// Mounts the routes of the parts the application keeps, below the
    /// prefix, each following the application's trailing slash; says where
    /// the token and the sign-out are (`SignInRoutes`, for the testing
    /// client and the docs' sign-in), and gives the routes' description to
    /// the OpenAPI document.
    pub(super) fn mount(setup: &mut Setup<'_>, config: &Arc<Config<U>>) {
        let routes = Arc::new(Routes {
            config: config.clone(),
        });
        let path = |p: &str| format!("{}{p}", config.prefix);
        let parts = &config.parts;
        setup.service(zeste::api::SignInRoutes {
            token: path("/token"),
            logout: parts.logout.then(|| path("/logout")),
        });
        macro_rules! route {
            ($method:ident, $path:expr, $handler:ident $(, $arg:expr)*) => {{
                let routes = routes.clone();
                setup.route(Route::$method(&path($path), move |call| {
                    let routes = routes.clone();
                    // Its answers and mails in the request's language.
                    let lang = crate::lang::of(&call);
                    crate::lang::scope(lang, async move {
                        // A browser's cookies: the refresh token read, the
                        // tokens set, a sign-out's cleared.
                        let Some(cookies) = routes.config.cookies.clone() else {
                            return routes.$handler(call $(, $arg)*).await;
                        };
                        let path = call.request.path.clone();
                        let browser = match crate::browser::Browser::of(&call) {
                            Ok(browser) => browser,
                            Err(elsewhere) => return elsewhere,
                        };
                        let answer = routes.$handler(cookies.before(call) $(, $arg)*).await;
                        let lives = (routes.config.access, routes.config.refresh);
                        // A page's form: to a page, not JSON.
                        crate::browser::answered(browser, cookies.after(&path, &routes.config.prefix, lives, answer))
                    })
                }).follows_trailing_slash());
            }};
        }
        if let Some(cookies) = &config.cookies {
            setup.service(cookies.session());
            setup.service(zeste::api::session::Renewals(routes.clone()));
        }
        let described = config.clone();
        setup.describe(move |document| describe(document, &described));
        route!(post, "/token", token);
        route!(post, "/token/refresh", refresh);
        if parts.me {
            route!(get, "/me", me);
            if config.me.is_some() {
                route!(patch, "/me", me_update);
            }
        }
        if parts.password {
            route!(post, "/password", password);
        }
        if parts.logout {
            route!(post, "/logout", logout);
            route!(post, "/logout/all", logout_all);
        }
        if parts.codes {
            route!(post, "/code", code);
            route!(post, "/code/token", code_token);
        }
        if parts.reset {
            route!(post, "/pwreset", send_token, Kind::Reset);
            route!(post, "/pwreset/process", reset_process);
        }
        if parts.activation {
            route!(post, "/activate", send_token, Kind::Activate);
            route!(post, "/activate/process", activate_process);
        }
        if config.registration.is_some() {
            #[cfg(feature = "pages")]
            setup.service(crate::pages::SignUps::of(routes.clone()));
            route!(post, "/register", register);
        }
        if config.verify_email && config.me.is_some() && parts.me {
            route!(post, "/email/confirm", email_confirm);
        }
        if config.api_tokens {
            route!(get, "/tokens", token_list);
            route!(post, "/tokens", token_create);
            Self::revoke_route(setup, &routes, &path("/tokens/*"));
        }
    }

    /// `DELETE {prefix}/tokens/*`: a token revoked (a path that ends
    /// with its key), answered in the request's language.
    fn revoke_route(setup: &mut Setup<'_>, routes: &Arc<Routes<U>>, path: &str) {
        let revoke = routes.clone();
        setup.route(Route::new(zeste::api::Method::Delete, path, move |call| {
            let routes = revoke.clone();
            let lang = crate::lang::of(&call);
            crate::lang::scope(lang, async move { routes.token_revoke(call).await })
        }));
    }

    /// Counts an attempt under each of `keys` (those that are there), in
    /// the application's throttle's counters: the `429` of the first one
    /// past [`Auth::attempts`](crate::Auth::attempts), with `Retry-After`.
    /// A key past it is not counted, nor the keys after it.
    async fn limited<const N: usize>(
        &self,
        state: &zeste::api::AppState,
        keys: [Option<String>; N],
    ) -> Option<Answer> {
        let refused = self.count(state.throttling(), keys).await.err()?;
        Some(refused.answer_in(&crate::lang::current()))
    }

    /// Counts an attempt under each of `keys`: what takes it back, or the
    /// verdict of the first key past the limit.
    async fn count<const N: usize>(
        &self,
        throttling: Option<&Throttling>,
        keys: [Option<String>; N],
    ) -> Result<Vec<Counted>, Verdict> {
        let Some(throttling) = throttling else {
            return Ok(Vec::new());
        };
        let mut attempt = Vec::new();
        for key in keys.into_iter().flatten() {
            let key = format!("auth:{key}");
            match throttling.count_one(&key, self.config.attempts).await {
                Some((verdict, _)) if verdict.refused() => return Err(verdict),
                Some((_, counted)) => attempt.push(counted),
                None => {}
            }
        }
        Ok(attempt)
    }

    /// Counts the attempt of a sign-in (by a password, a code, the old
    /// password of a change) per account, `login`, and per address, then
    /// makes it, `signed`: taken back when it succeeds (a `200`), so that
    /// the limit counts the failures alone. Those before it stay counted:
    /// signing in to one's own account does not clear an address's limit.
    async fn limited_sign_in(
        &self,
        state: &zeste::api::AppState,
        login: &str,
        address: Option<IpAddr>,
        signed: impl Future<Output = Answer>,
    ) -> Answer {
        let keys = [
            Some(format!("u:{}", login.to_lowercase())),
            address.map(|a| format!("a:{a}")),
        ];
        let attempt = match self.count(state.throttling(), keys).await {
            Ok(attempt) => attempt,
            Err(verdict) => return verdict.answer_in(&crate::lang::current()),
        };
        let answer = signed.await;
        if answer.status == 200
            && let Some(throttling) = state.throttling()
        {
            for counted in attempt {
                throttling.take_back(counted).await;
            }
        }
        answer
    }

    /// The signed-in user of a route that needs one, and the request's
    /// context (its query parameters); 401 for none.
    async fn signed_in(&self, call: &RouteCall) -> Result<(Ctx, zeste::query::UserKey), Answer> {
        let ctx = call
            .state
            .ctx_of(&call.request)
            .await
            .map_err(|error| Answer::error_in(&error, &crate::lang::current()))?;
        let Some(id) = ctx.user.as_ref().map(|user| user.id) else {
            return Err(Answer::error_in(
                &ApiError::Unauthorized,
                &crate::lang::current(),
            ));
        };
        let params = zeste::api::QueryParams::parse(&call.request.query);
        Ok((ctx.with_params(&params), id))
    }
}

/// The body of a request, as simplejwt reads one: a JSON object, or a
/// form; empty for anything else (the missing fields are then said).
fn body(request: &Request) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(&request.body) {
        Ok(Value::Object(map)) => map,
        _ => match std::str::from_utf8(&request.body) {
            // A form, as simplejwt reads one too.
            Ok(text)
                if request
                    .header("content-type")
                    .is_some_and(|t| t.starts_with("application/x-www-form-urlencoded")) =>
            {
                zeste::api::QueryParams::parse(text)
                    .pairs()
                    .into_iter()
                    .map(|(k, v)| (k, Value::String(v)))
                    .collect()
            }
            _ => Map::new(),
        },
    }
}

/// The values of `fields`, in their order, or DRF's `400` naming each one
/// missing or empty.
fn required<'a>(body: &'a Map<String, Value>, fields: &[&str]) -> Result<Vec<&'a str>, Answer> {
    let mut missing = Map::new();
    let mut values = Vec::new();
    for field in fields {
        match body.get(*field).and_then(Value::as_str) {
            Some(v) if !v.is_empty() => values.push(v),
            _ => {
                let required = zeste::api::Msg::Required.text(crate::lang::current());
                missing.insert((*field).to_owned(), json!([required]));
            }
        }
    }
    match missing.is_empty() {
        true => Ok(values),
        false => Err(Answer::value(400, &Value::Object(missing))),
    }
}

/// simplejwt's refusal of a sign-in: the same whatever was wrong (the
/// name, the password, an inactive account).
fn refused() -> Answer {
    Answer::value(401, &json!({ "detail": AuthMsg::Credentials.now() }))
}

/// The refusal of an account whose address is not confirmed, its password
/// right.
fn not_confirmed() -> Answer {
    let detail = AuthMsg::NotConfirmed.now();
    Answer::value(401, &json!({ "detail": detail, "code": "not_confirmed" }))
}

/// simplejwt's refusal of a token.
fn token_invalid() -> Answer {
    let detail = AuthMsg::TokenInvalid.now();
    Answer::value(401, &json!({ "detail": detail, "code": "token_not_valid" }))
}

/// simplejwt's refusal of a token signed out.
fn token_blacklisted() -> Answer {
    let detail = AuthMsg::TokenBlacklisted.now();
    Answer::value(401, &json!({ "detail": detail, "code": "token_not_valid" }))
}

/// `{success}`: a `200`, or a `400` when false (a wrong token).
fn success(ok: bool) -> Answer {
    Answer::value(if ok { 200 } else { 400 }, &json!({ "success": ok }))
}

/// A `500`, the error logged: what a request is told of a failure that is
/// not its own.
fn internal(error: impl std::fmt::Display) -> Answer {
    tracing::error!(target: "zeste::auth", %error, "sign-in failed");
    let detail = zeste::api::Msg::Internal.text(crate::lang::current());
    Answer::value(500, &json!({ "detail": detail }))
}
