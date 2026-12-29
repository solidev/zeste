//! A download's own headers: its cache ([`Cache`], `Cache-Control`), the
//! application's default ([`Application::download_cache`]), and headers
//! of the action's ([`Download::header`]), zeste's own never replaced.

use std::time::Duration;

use super::Download;
use crate::app::Application;
use crate::auth::Ctx;
use crate::call::Answer;

/// How long a browser (and a proxy) keeps a file an action answers: its
/// `Cache-Control`.
///
/// ```ignore
/// # // from: examples/services/src/projects/files.rs#cache
/// // Kept an hour by the user's browser, by no proxy.
/// let kept = Cache::private(Duration::from_secs(3600));
/// let file = Download::stored(key).cache(kept);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cache {
    kind: Kind,
    max_age: Duration,
    immutable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Private,
    Public,
    NoStore,
}

impl Cache {
    /// Kept `max_age` by the user's browser only: a file behind a
    /// sign-in (`private, max-age=…`).
    pub fn private(max_age: Duration) -> Cache {
        Cache::of(Kind::Private, max_age)
    }

    /// Kept `max_age` by the browser and the proxies between
    /// (`public, max-age=…`): a file anyone may read.
    pub fn public(max_age: Duration) -> Cache {
        Cache::of(Kind::Public, max_age)
    }

    /// Never kept (`no-store`).
    pub fn no_store() -> Cache {
        Cache::of(Kind::NoStore, Duration::ZERO)
    }

    /// Never asked again while it is kept (`immutable`): a file whose URL
    /// changes when it does.
    pub fn immutable(mut self) -> Cache {
        self.immutable = true;
        self
    }

    fn of(kind: Kind, max_age: Duration) -> Cache {
        Cache {
            kind,
            max_age,
            immutable: false,
        }
    }

    /// Its `Cache-Control` value.
    pub fn header(&self) -> String {
        let scope = match self.kind {
            Kind::NoStore => return "no-store".to_owned(),
            Kind::Private => "private",
            Kind::Public => "public",
        };
        let mut value = format!("{scope}, max-age={}", self.max_age.as_secs());
        if self.immutable {
            value.push_str(", immutable");
        }
        value
    }
}

/// The application's default cache of the files its actions answer.
#[derive(Clone)]
struct DefaultCache(Cache);

impl Application {
    /// The `Cache-Control` of every file an action answers
    /// ([`Download`]) that says none (`.cache(..)`): none without it.
    pub fn download_cache(self, cache: Cache) -> Application {
        self.service(DefaultCache(cache))
    }
}

/// The headers zeste writes on a download itself: an action's
/// [`Download::header`] does not replace them (a wrong length or tag
/// would break ranges and `304`s; the cache is [`Download::cache`]).
pub const ZESTE_OWN: &[&str] = &[
    "content-type",
    "content-length",
    "content-range",
    "accept-ranges",
    "etag",
    "last-modified",
    "content-disposition",
    "cache-control",
];

impl Download {
    /// Its `Cache-Control` (the application's default
    /// [`Application::download_cache`] otherwise).
    pub fn cache(mut self, cache: Cache) -> Download {
        self.cache = Some(cache);
        self
    }

    /// A header of the action's on the answer (`X-Robots-Tag`,
    /// `Content-Language`). One of [`ZESTE_OWN`] is not replaced: zeste's
    /// wins, and a debug build says so in the log.
    pub fn header(mut self, name: &str, value: impl Into<String>) -> Download {
        self.headers.push((name.to_ascii_lowercase(), value.into()));
        self
    }
}

/// What the download says of its answer, once made: its cache, else the
/// application's; its own headers. A refusal (`4xx`, `5xx`) is left as
/// it is.
pub(super) fn finish(
    ctx: &Ctx,
    cache: Option<Cache>,
    headers: Vec<(String, String)>,
    answer: &mut Answer,
) {
    if answer.status >= 400 {
        return;
    }
    let cache = cache.or_else(|| ctx.service::<DefaultCache>().map(|d| d.0.clone()));
    if let Some(cache) = cache {
        answer.set_header("cache-control", cache.header());
    }
    for (name, value) in headers {
        if ZESTE_OWN.contains(&name.as_str()) {
            #[cfg(debug_assertions)]
            tracing::warn!(
                target: "zeste::download",
                "a download's header `{name}` is zeste's: it is not replaced"
            );
            continue;
        }
        answer.set_header(&name, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cache_s_header() {
        let hour = Duration::from_secs(3600);
        assert_eq!(Cache::private(hour).header(), "private, max-age=3600");
        assert_eq!(
            Cache::public(hour).immutable().header(),
            "public, max-age=3600, immutable"
        );
        assert_eq!(Cache::no_store().immutable().header(), "no-store");
    }
}
