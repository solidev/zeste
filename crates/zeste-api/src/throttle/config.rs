//! The application's rates ([`Throttle`]'s builder) and what they resolve
//! to once the environment is read (`ZESTE_THROTTLE_ANON`,
//! `ZESTE_THROTTLE_USER` over the code's): the defaults every operation
//! without its own is counted with, and the settings' problems.

use super::{Defaults, IntoRate, Rate, Throttle};

impl Throttle {
    /// No rate: what [`Throttle::user`], [`Throttle::scope`] or
    /// [`Throttle::rate_limit_headers`] start from when anonymous
    /// requests are not throttled.
    pub fn new() -> Throttle {
        Throttle::default()
    }

    /// The requests without a user, per client address (DRF's
    /// `AnonRateThrottle`).
    pub fn anonymous(rate: impl IntoRate) -> Throttle {
        Throttle {
            anonymous: Some(rate.into_rate()),
            ..Throttle::default()
        }
    }

    /// Each user's requests (DRF's `UserRateThrottle`).
    pub fn user(mut self, rate: impl IntoRate) -> Throttle {
        self.user = Some(rate.into_rate());
        self
    }

    /// The rate of the scope `name`, for the operations that name it
    /// without a rate (`throttle(scope = "uploads")`), per user or per
    /// address (DRF's `ScopedRateThrottle`).
    pub fn scope(mut self, name: &str, rate: impl IntoRate) -> Throttle {
        self.scopes.push((name.to_owned(), rate.into_rate()));
        self
    }

    /// The `RateLimit-Limit`, `RateLimit-Remaining` and `RateLimit-Reset`
    /// headers (the IETF draft's) on every answer of a throttled
    /// operation. Off by default: a `429` always has `Retry-After`.
    pub fn rate_limit_headers(mut self) -> Throttle {
        self.headers = true;
        self
    }

    /// The rates that do not read, in words.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (what, rate) in [("anonymous", &self.anonymous), ("user", &self.user)] {
            if let Some(Err(why)) = rate {
                out.push(format!("Throttle's {what} rate: {why}"));
            }
        }
        for (name, rate) in &self.scopes {
            if let Err(why) = rate {
                out.push(format!("Throttle's rate of the scope `{name}`: {why}"));
            }
        }
        out
    }

    /// The scopes it gives a rate, by name.
    pub fn scope_names(&self) -> impl Iterator<Item = &str> {
        self.scopes.iter().map(|(name, _)| name.as_str())
    }
}

/// `ZESTE_THROTTLE_ANON` or `ZESTE_THROTTLE_USER`, read: `None` when unset
/// (or set to nothing).
fn env_rate(name: &str) -> Result<Option<Rate>, String> {
    match zeste_db::settings::text(name) {
        None => Ok(None),
        Some(text) => Rate::parse(&text)
            .map(Some)
            .map_err(|why| format!("{name}={text}: {why}")),
    }
}

/// What is wrong with the throttle's variables: `ZESTE_THROTTLE`,
/// `ZESTE_THROTTLE_ANON`, `ZESTE_THROTTLE_USER`.
pub fn setting_problems() -> Vec<String> {
    [
        env_rate(zeste_db::settings::THROTTLE_ANON).err(),
        env_rate(zeste_db::settings::THROTTLE_USER).err(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The application's rates with the environment's over them.
pub(super) fn defaults(throttle: &Throttle) -> Defaults {
    let ok = |rate: &Option<Result<Rate, String>>| rate.as_ref().and_then(|r| r.clone().ok());
    Defaults {
        anonymous: env_rate(zeste_db::settings::THROTTLE_ANON)
            .ok()
            .flatten()
            .or_else(|| ok(&throttle.anonymous)),
        user: env_rate(zeste_db::settings::THROTTLE_USER)
            .ok()
            .flatten()
            .or_else(|| ok(&throttle.user)),
        scopes: throttle
            .scopes
            .iter()
            .filter_map(|(name, rate)| Some((name.clone(), rate.clone().ok()?)))
            .collect(),
    }
}

/// Does the application throttle the operations that say nothing: rates
/// of its own or of the environment, and `ZESTE_THROTTLE` not `off`?
pub fn application_throttles(throttle: &Throttle) -> bool {
    let defaults = defaults(throttle);
    !zeste_db::settings::throttle_off().unwrap_or(false)
        && (defaults.anonymous.is_some() || defaults.user.is_some())
}
