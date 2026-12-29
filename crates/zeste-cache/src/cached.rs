//! The answers of resources kept: `Cache::cached`, called by the cache's
//! hook (`plugin.rs`) for a list, a retrieve or a `cached` action of a
//! resource it keeps, and what it shares with [`ETags`](super::ETags): the
//! answer with its `ETag` and its 304 (`answered`), the hash.
//!
//! An entry's key holds the generations of the tables the answer read: a
//! write raises a table's generation, and every entry that read it is out
//! of reach.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{By, Cache, Config};
use zeste::api::params::RawParams as _;
use zeste::api::{Answer, Call, Ctx, Next};

impl Cache {
    /// Serves a list or a retrieve from the cache, or keeps its answer.
    pub(super) async fn cached(&self, call: &Call<'_>, next: Next<'_>, config: Config) -> Answer {
        let Some(ctx) = call.ctx() else {
            return next.run(call).await;
        };
        // Refused: nothing to keep.
        let Some(who) = who(call, ctx, &config) else {
            return next.run(call).await;
        };
        let database = ctx.db.database().to_owned();
        // A list's or a retrieve's: what its selected fields read too; an
        // action's: its host's and those it names. An answer that read
        // tables that cannot be told is not kept.
        let Some(tables) = call.tables() else {
            return next.run(call).await;
        };
        let (generations, last_write) = self.generations(&database, &tables).await;
        let key = self.answer_key(call, &who, &generations);
        let fresh = wants_fresh(call);
        if !fresh
            && let Some(entry) = self.inner.store.get(&key).await
            && let Some((etag, modified, body)) = split(&entry)
        {
            return answered(call, 200, etag, modified, body.to_vec(), "hit");
        }
        let answer = next.run(call).await;
        // A streamed body is never held, nor kept.
        if answer.status != 200 || answer.is_streamed() {
            return answer;
        }
        let late = ctx.db.is_read_only()
            && now_ms().saturating_sub(last_write) < self.inner.lag.as_millis();
        self.keep(call, &key, answer, config.ttl, late, fresh).await
    }

    /// What tells two states of `tables` (of the default database) apart:
    /// the generations of the epoch and of each table, which a committed
    /// write raises. What a key of something read from them holds (a
    /// page's), so that a write makes it unreachable.
    pub async fn stamp(&self, tables: &[&str]) -> String {
        // The raises of this process's committed writes first.
        self.settled().await;
        let (generations, _) = self
            .generations(zeste::query::DEFAULT_DATABASE, tables)
            .await;
        generations.join(",")
    }

    /// The generations of the epoch and of each table, as the key holds
    /// them, and when one of the tables was last written to (in
    /// milliseconds, 0 for long ago), in one round trip.
    async fn generations(&self, database: &str, tables: &[&str]) -> (Vec<String>, u128) {
        let mut keys = vec![self.key("epoch")];
        for table in tables {
            keys.push(self.key(&format!("g:{database}:{table}")));
        }
        for table in tables {
            keys.push(self.key(&format!("w:{database}:{table}")));
        }
        let values = self.inner.store.get_many(&keys).await;
        let text = |v: &Option<Vec<u8>>| {
            v.as_deref()
                .and_then(|v| std::str::from_utf8(v).ok())
                .unwrap_or("0")
                .to_owned()
        };
        let generations: Vec<String> = values[..=tables.len()].iter().map(text).collect();
        let last_write = values[tables.len() + 1..]
            .iter()
            .filter_map(|v| text(v).parse::<u128>().ok())
            .max()
            .unwrap_or(0);
        (generations, last_write)
    }

    /// The entry's key: the path, then the hash of what tells two answers
    /// apart (the operation, the object, the path's segments, the
    /// parameters, who asks, the request's languages, the generations).
    fn answer_key(&self, call: &Call<'_>, who: &str, generations: &[String]) -> String {
        // A fresh answer asked for is not another answer: its parameter is
        // not in the key.
        let mut params: Vec<_> = call
            .params
            .pairs()
            .into_iter()
            .filter(|(name, _)| !FRESH_PARAMS.contains(&name.as_ref()))
            .collect();
        params.sort();
        // The operation's name: a list and its `get_flags` have the same
        // path and parameters.
        // The id, and the segments of a path that has some
        // (`/lines/3/delays`): two answers.
        let segments: Vec<(&str, &str)> = call.request.segments.iter().collect();
        // The languages a translated field is read along (`i18n = one`, an
        // ordering by a translated name): two languages, two answers.
        #[cfg(feature = "i18n")]
        let langs = call.ctx().map(Ctx::lang_indexes).unwrap_or_default();
        #[cfg(not(feature = "i18n"))]
        let langs: [usize; 0] = [];
        let full = format!(
            "{}|{}|{}|{:?}|{:?}|{who}|{langs:?}|{}",
            call.path(),
            call.operation.name(),
            call.id.unwrap_or(""),
            segments,
            params,
            generations.join(","),
        );
        self.key(&format!("a:{}:{}", call.path(), hash(full.as_bytes())))
    }

    /// Keeps a 200 read from the database under `key` (unless it is
    /// `late`: read on a replica that may not have a recent write yet), and
    /// answers it with the cache's headers and its own.
    async fn keep(
        &self,
        call: &Call<'_>,
        key: &str,
        answer: Answer,
        ttl: Duration,
        late: bool,
        fresh: bool,
    ) -> Answer {
        let etag = format!("\"{}\"", hash(&answer.body));
        let modified = now_ms() / 1000;
        if !late {
            let mut entry = format!("{etag}\n{modified}\n").into_bytes();
            entry.extend_from_slice(&answer.body);
            self.inner.store.set(key, entry, ttl).await;
        }
        let state = match fresh {
            true => "refresh",
            false => "miss",
        };
        let mut answered = answered(call, 200, &etag, modified, answer.body, state);
        for (name, value) in answer.headers {
            if answered.header(&name).is_none() {
                answered.set_header(&name, value);
            }
        }
        answered
    }
}

/// Whom an entry is for, by what the resource says ([`By`]): the user
/// and their rights (`u…`, `anon`), their groups (`g…`), the rule that let
/// them in (`r…`), everyone (`all`), the application's key (`c…`); `None`
/// when the rule refuses the call (nothing is sent from the cache, nothing
/// kept).
fn who(call: &Call<'_>, ctx: &Ctx, config: &Config) -> Option<String> {
    // A nested form's answer is kept per user, unless it is everyone's or
    // the application's key, or the application checked it
    // (`cache_by_checked`): its parents are read through their own rules,
    // which the resource's rule and the user's groups say nothing of.
    #[cfg(feature = "nested-routes")]
    let by = match (&config.by, call.form().is_some()) {
        (By::Groups | By::Mode, true) if !config.checked => &By::User,
        (by, _) => by,
    };
    #[cfg(not(feature = "nested-routes"))]
    let by = &config.by;
    // A shared entry is never sent to a user the rule refuses.
    let rule = match by.is_shared() {
        true => Some(call.served.rule(ctx, call.operation.name())?),
        false => None,
    };
    Some(match (by, rule) {
        (By::Mode, Some(rule)) => format!("r{rule}"),
        _ => by.part(ctx),
    })
}

/// The answer of a cached resource: its body, or a 304 when the client has
/// it already.
pub(super) fn answered(
    call: &Call<'_>,
    status: u16,
    etag: &str,
    modified: u128,
    body: Vec<u8>,
    state: &str,
) -> Answer {
    let fresh = call
        .header("if-none-match")
        .is_some_and(|sent| sent.split(',').any(|tag| tag.trim() == etag));
    let mut answer = match fresh {
        true => Answer::new(304),
        false => Answer::json(status, body),
    };
    answer.set_header("etag", etag);
    answer.set_header("last-modified", http_date(modified));
    answer.set_header("cache-control", "no-cache, must-revalidate");
    // Who asks (a token, a session's cookie) and in which language.
    let vary = match cfg!(feature = "i18n") {
        true => "Authorization, Cookie, Accept-Language",
        false => "Authorization, Cookie",
    };
    answer.set_header("vary", vary);
    answer.set_header("x-zeste-cache", state);
    answer
}

/// An entry read back: its `ETag`, when it was made (in seconds), its
/// body; `None` for what is not an entry.
fn split(entry: &[u8]) -> Option<(&str, u128, &[u8])> {
    let first = entry.iter().position(|b| *b == b'\n')?;
    let second = first + 1 + entry[first + 1..].iter().position(|b| *b == b'\n')?;
    let etag = std::str::from_utf8(&entry[..first]).ok()?;
    let modified = std::str::from_utf8(&entry[first + 1..second])
        .ok()?
        .parse()
        .ok()?;
    Some((etag, modified, &entry[second + 1..]))
}

/// Now, in milliseconds since the Unix epoch (0 for a clock before it).
pub(super) fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

/// `seconds` since the epoch as HTTP writes a date.
fn http_date(seconds: u128) -> String {
    let time = jiff::Timestamp::from_second(seconds as i64).unwrap_or_default();
    time.strftime("%a, %d %b %Y %H:%M:%S GMT").to_string()
}

/// FNV-1a twice, with two offsets: 32 hex digits, the same in every
/// process and every version.
pub fn hash(bytes: &[u8]) -> String {
    let fnv = |mut h: u64| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    };
    format!(
        "{:016x}{:016x}",
        fnv(0xcbf2_9ce4_8422_2325),
        fnv(0x6c62_272e_07bb_0142)
    )
}

/// The parameters that ask for a fresh answer: `no_cache`, what a real
/// Django application's cache reads, and `nocache`, what its front end
/// sends.
pub const FRESH_PARAMS: [&str; 2] = ["no_cache", "nocache"];

/// Does the request ask for an answer read from the database, not the
/// cache's? `Cache-Control: no-cache` (or `Pragma: no-cache`), or
/// `no_cache` / `nocache` with a value. The answer read then takes the old
/// one's place in the cache.
fn wants_fresh(call: &Call<'_>) -> bool {
    let says_no_cache = |name: &str| {
        call.request.header(name).is_some_and(|value| {
            value
                .split(',')
                .any(|part| part.trim().eq_ignore_ascii_case("no-cache"))
        })
    };
    FRESH_PARAMS
        .iter()
        .any(|name| call.params.value(name).is_some())
        || says_no_cache("cache-control")
        || says_no_cache("pragma")
}
