//! [`Throttling`]: the throttle of a running application. A request is
//! counted in the budget its operation's declaration picks (an action's,
//! its host's, the application's), its count weighted over the sliding
//! window ([`judged`]), and the [`Verdict`] answered: a `429` with
//! `Retry-After` when refused, the `RateLimit-*` headers when asked.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::json;

use super::config::defaults;
use super::{Counters, Declared, Rate, Throttle, Throttling};
use crate::call::{Answer, Operation};
use crate::serve::Served;

/// What one count said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    /// The rate it was counted against.
    pub rate: Rate,
    /// The requests still allowed now.
    pub remaining: u64,
    /// The seconds until the current window ends.
    pub reset: u64,
    /// Refused: the seconds until a request would be let through.
    pub retry_after: Option<u64>,
}

/// A request counted, that may be taken back
/// ([`Throttling::take_back`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counted {
    /// The window it was counted in.
    window: String,
}

impl Verdict {
    /// Was the request refused?
    pub fn refused(&self) -> bool {
        self.retry_after.is_some()
    }

    /// The `429` of a refused request: `Retry-After` and DRF's body.
    pub fn answer(&self) -> Answer {
        self.answer_in(&crate::messages::English)
    }

    /// The same, its message in the language `lang` says (the request's).
    pub fn answer_in(&self, lang: &dyn zeste_query::translate::HasLanguage) -> Answer {
        use zeste_query::translate::Translate;
        let wait = self.retry_after.unwrap_or(1);
        let detail = crate::Msg::Throttled { n: wait }.text(lang);
        let mut answer = Answer::value(429, &json!({ "detail": detail }));
        answer.set_header("retry-after", wait.to_string());
        answer
    }

    /// The `RateLimit-*` headers (the IETF draft's), on `answer`.
    pub fn headers(&self, answer: &mut Answer) {
        answer.set_header("ratelimit-limit", self.rate.count().to_string());
        answer.set_header("ratelimit-remaining", self.remaining.to_string());
        answer.set_header("ratelimit-reset", self.reset.to_string());
    }
}

/// The sliding-window counter's arithmetic: `previous` and `current`
/// (this request counted) at `elapsed` seconds into a window of
/// `seconds`, for `count` requests a window.
pub(super) fn judged(rate: Rate, previous: u64, current: u64, elapsed: f64) -> Verdict {
    let (n, w) = (f64::from(rate.count), f64::from(rate.seconds));
    let left = ((w - elapsed) / w).clamp(0.0, 1.0);
    let weighted = previous as f64 * left + current as f64;
    let reset = (w - elapsed).ceil().max(1.0) as u64;
    if weighted <= n {
        return Verdict {
            rate,
            remaining: (n - weighted).floor().max(0.0) as u64,
            reset,
            retry_after: None,
        };
    }
    // Refused, and not counted: when would one more fit?
    let (p, c) = (previous as f64, current.saturating_sub(1) as f64);
    let wait = if c + 1.0 <= n && p > 0.0 {
        // In this window, once enough of the previous one has slid out.
        let fraction = 1.0 - (n - c - 1.0) / p;
        (fraction * w - elapsed).max(0.0)
    } else {
        // In the next one, once enough of this one has slid out.
        let fraction = match c > 0.0 {
            true => (1.0 - (n - 1.0) / c).max(0.0),
            false => 0.0,
        };
        (w - elapsed) + fraction * w
    };
    Verdict {
        rate,
        remaining: 0,
        reset,
        retry_after: Some(wait.ceil().max(1.0) as u64),
    }
}

impl Throttling {
    /// The throttle of `throttle`, counting in `counters`.
    pub fn new(throttle: &Throttle, counters: Arc<dyn Counters>) -> Throttling {
        Throttling {
            on: AtomicBool::new(!zeste_db::settings::throttle_off().unwrap_or(false)),
            defaults: defaults(throttle),
            headers: throttle.headers,
            counters,
        }
    }

    /// Whether requests are throttled now.
    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Turns it on or off: a test's (`t.throttle(true)`).
    pub fn set_on(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    /// The counters it counts in.
    pub fn counters(&self) -> &Arc<dyn Counters> {
        &self.counters
    }

    /// Counts one request under `key` at `rate`, whether the throttle is
    /// on or not (zeste-auth's limits on attempts count so): `None` when
    /// the counters failed, and the request is let through.
    pub async fn count(&self, key: &str, rate: Rate) -> Option<Verdict> {
        let (verdict, _) = self.count_one(key, rate).await?;
        Some(verdict)
    }

    /// The same, with what takes the request back once it proves not to
    /// be one to limit: a sign-in that succeeds.
    pub async fn count_one(&self, key: &str, rate: Rate) -> Option<(Verdict, Counted)> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        let w = u64::from(rate.seconds);
        let index = (now as u64) / w;
        let elapsed = now - (index * w) as f64;
        let current = format!("throttle:{key}:{w}:{index}");
        let previous = format!("throttle:{key}:{w}:{}", index.saturating_sub(1));
        let ttl = Duration::from_secs(2 * w);
        let (current_count, previous_count) =
            match self.counters.hit(&current, &previous, ttl).await {
                Ok(counts) => counts,
                Err(why) => {
                    tracing::warn!(
                        target: "zeste::throttle",
                        "the throttle's counters failed, the request is let through: {why}"
                    );
                    return None;
                }
            };
        let verdict = judged(rate, previous_count, current_count, elapsed);
        if verdict.refused()
            && let Err(why) = self.counters.take_back(&current).await
        {
            tracing::warn!(target: "zeste::throttle", "the throttle's counters failed: {why}");
        }
        Some((verdict, Counted { window: current }))
    }

    /// Takes back a request [`Throttling::count_one`] counted and let
    /// through (a refused one is not counted).
    pub async fn take_back(&self, counted: Counted) {
        if let Err(why) = self.counters.take_back(&counted.window).await {
            tracing::warn!(target: "zeste::throttle", "the throttle's counters failed: {why}");
        }
    }

    /// The budget and the rate a request of `operation` of `served` is
    /// counted in, by a user or not: `None` when it is not throttled.
    pub fn applied(
        &self,
        served: &dyn Served,
        operation: &Operation,
        user: bool,
    ) -> Option<(String, Rate)> {
        // A nested form counts in its resource's budget.
        let path = crate::serve::own_path(served);
        let own = match operation {
            Operation::Action { name, throttle, .. } => {
                throttle.map(|declared| (format!("{path}#{name}"), declared))
            }
            _ => None,
        };
        let declared = own.or_else(|| {
            served
                .throttle()
                .map(|declared| (path.to_owned(), declared))
        });
        let pick = |anonymous: Option<Rate>, users: Option<Rate>| match user {
            true => users,
            false => anonymous,
        };
        match declared {
            Some((_, Declared::None)) => None,
            Some((
                budget,
                Declared::Rates {
                    scope,
                    anonymous,
                    user: users,
                },
            )) => match scope {
                Some(scope) => {
                    let rate = match (anonymous, users) {
                        (None, None) => self.defaults.scopes.get(scope).copied(),
                        _ => pick(anonymous, users),
                    }?;
                    Some((format!("scope:{scope}"), rate))
                }
                None => Some((budget, pick(anonymous, users)?)),
            },
            None => Some((
                "*".to_owned(),
                pick(self.defaults.anonymous, self.defaults.user)?,
            )),
        }
    }

    /// Counts a request of `operation` of `served`, from `user` or from
    /// `address`: `None` when it is not throttled (or the throttle is
    /// off, or the counters failed).
    pub async fn check(
        &self,
        served: &dyn Served,
        operation: &Operation,
        user: Option<zeste_query::UserKey>,
        address: Option<IpAddr>,
    ) -> Option<Verdict> {
        if !self.is_on() {
            return None;
        }
        let (budget, rate) = self.applied(served, operation, user.is_some())?;
        let who = match (user, address) {
            (Some(id), _) => format!("u:{id}"),
            (None, Some(address)) => format!("a:{address}"),
            (None, None) => "a:unknown".to_owned(),
        };
        self.count(&format!("{budget}:{who}"), rate).await
    }

    /// Counts a request of a plugin's route that opted in
    /// ([`Route::throttled`](crate::Route::throttled)) in the
    /// application's budget, its user read from its credentials: `None`
    /// when it is not throttled.
    pub async fn check_route(
        &self,
        state: &crate::AppState,
        request: &crate::Request,
    ) -> Option<Verdict> {
        if !self.is_on() {
            return None;
        }
        let (authorization, _) = crate::session::credentials(&state.services, request);
        let user = state
            .auth
            .authenticate(&state.db, authorization.as_deref())
            .await
            .ok()
            .flatten()
            .map(|user| user.id);
        let rate = match user {
            Some(_) => self.defaults.user,
            None => self.defaults.anonymous,
        }?;
        let who = match (user, state.client_address(request)) {
            (Some(id), _) => format!("u:{id}"),
            (None, Some(address)) => format!("a:{address}"),
            (None, None) => "a:unknown".to_owned(),
        };
        self.count(&format!("*:{who}"), rate).await
    }

    /// Whether the answers carry the `RateLimit-*` headers.
    pub fn rate_limit_headers(&self) -> bool {
        self.headers
    }
}

/// The proxies whose `X-Forwarded-For` tells a client's address
/// ([`Application::trusted_proxies`](crate::Application::trusted_proxies)):
/// a service of the application, which the throttle, zeste-auth and the
/// audit log read.
#[derive(Debug, Clone, Default)]
pub struct TrustedProxies(pub Arc<[crate::Proxy]>);
