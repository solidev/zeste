//! Throttling: how many requests a client may send in a window of time.
//!
//! Off unless the application turns it on: nothing is counted until a
//! rate is set, for the whole application ([`Application::throttle`],
//! `ZESTE_THROTTLE_ANON`, `ZESTE_THROTTLE_USER`) or on a resource, a view,
//! an endpoint or an action (`throttle(..)` in their attribute).
//!
//! ```ignore
//! # // from: examples/api/src/lib.rs#throttle
//! .throttle(Throttle::anonymous("100/minute").user("1000/minute"))
//!
//! # // from: examples/api/src/journeys/board.rs#throttle
//! throttle(scope = "figures", user = "60/minute")
//!
//! # // from: examples/api/src/dashboard.rs#throttle
//! #[view(
//!     path = "dashboard",
//!     parameters(Period),
//!     throttle(scope = "figures", user = "60/minute")
//! )]
//!
//! # // from: examples/api/src/reservations/views.rs#throttle
//! #[action(POST, throttle(user = "5/minute"))]
//!
//! # // from: examples/api/src/signals.rs#throttle
//! #[endpoint(POST, path = "signals/departed", rule(staff), throttle(none))]
//! ```
//!
//! - **Kinds**: `anonymous` counts the requests without a user, per
//!   client address; `user` counts each user's (superusers and staff
//!   included, as DRF does); `scope = "name"` makes one budget of the
//!   operations that name it, per user or per address.
//! - **Budgets**: the most precise declaration wins: an action's own, then
//!   its resource's or view's, then the application's. An action without
//!   its own is counted in its resource's budget; an operation without any
//!   in the application's, one budget for the whole API (DRF's
//!   `AnonRateThrottle` and `UserRateThrottle`). `throttle(none)` takes an
//!   operation out.
//! - **The counters**: a sliding-window counter, the current fixed window
//!   and the previous one weighted by how much of it is still in the
//!   window; in the cache plugin's store when the application has one
//!   (in Redis, shared by every process), in this process's memory
//!   otherwise. A store that fails lets the request through, and a
//!   warning is logged.
//! - **The answer**: `429`, `Retry-After`, and DRF's body,
//!   `{"detail": "Request was throttled. Expected available in 42
//!   seconds."}`; the `RateLimit-*` headers on every answer of a throttled
//!   operation when the application asks ([`Throttle::rate_limit_headers`]).
//!
//! [`Application::throttle`]: crate::Application::throttle
//!
//! [`Rate`], [`Declared`], [`Throttle`] and [`Throttling`] are here; the
//! rest by concern: `rate.rs` (reading and writing a rate), `config.rs`
//! (the application's rates and the environment's), `counters.rs` (where
//! the requests are counted), `throttling.rs` (counting a request, the
//! verdict), `check.rs` (what `zeste check` says).

mod check;
mod config;
mod counters;
mod rate;
#[cfg(test)]
mod tests;
mod throttling;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub(crate) use check::problems;
pub use config::{application_throttles, setting_problems};
pub use counters::{Counters, MemoryCounters, SharedCounters};
pub use rate::{IntoRate, parse_rate};
pub use throttling::{Counted, TrustedProxies, Verdict};

/// A number of requests in a window of time: `100/hour`, `5/10minutes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rate {
    count: u32,
    seconds: u32,
}

/// What a resource, a view, an endpoint or an action says of its
/// throttling (`throttle(..)` in its attribute): nothing (`None` around
/// it) leaves it to the one above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declared {
    /// `throttle(none)`: not throttled, whatever the application says.
    None,
    /// Rates of its own, in a budget of its own or in its scope's.
    Rates {
        /// `scope = "name"`: one budget shared by the operations naming
        /// it.
        scope: Option<&'static str>,
        /// The rate of the anonymous requests, counted per client address.
        anonymous: Option<Rate>,
        /// The rate of each user's requests.
        user: Option<Rate>,
    },
}

/// The application's rates (DRF's `DEFAULT_THROTTLE_RATES`), given to
/// [`Application::throttle`](crate::Application::throttle):
/// `Throttle::anonymous("100/hour").user("1000/hour")`. A rate that does
/// not read is said by `zeste check` and when the application starts, and
/// counts nothing.
#[derive(Debug, Clone, Default)]
pub struct Throttle {
    anonymous: Option<Result<Rate, String>>,
    user: Option<Result<Rate, String>>,
    scopes: Vec<(String, Result<Rate, String>)>,
    headers: bool,
}

/// The rates in force: the application's, the environment's over them.
#[derive(Debug, Clone, Default)]
struct Defaults {
    anonymous: Option<Rate>,
    user: Option<Rate>,
    scopes: HashMap<String, Rate>,
}

/// The throttle of a running application: a service of its state. Its
/// rates, its counters, and whether it is on (`ZESTE_THROTTLE=off`, or a
/// test that did not turn it on).
pub struct Throttling {
    on: AtomicBool,
    defaults: Defaults,
    headers: bool,
    counters: Arc<dyn Counters>,
}
