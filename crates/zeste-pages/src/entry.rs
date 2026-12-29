//! A kept page or fragment in the cache's store: the tables it read when
//! it was made (recorded, [`zeste::db::record`]), their generations then,
//! its body. Read back only while no table moved; made once at once.

use std::future::Future;
use std::time::Duration;

use zeste::db::Recording;
use zeste_cache::Cache;

/// The body kept under `key`, when the tables it read were not written
/// since; told to the scope it is used in (an outer fragment).
pub(super) async fn kept(cache: &Cache, key: &str) -> Option<Vec<u8>> {
    let bytes = cache.get(key).await?;
    let (tables, stamp, body) = split(&bytes)?;
    let names: Vec<&str> = tables.iter().map(String::as_str).collect();
    if cache.stamp(&names).await != stamp {
        return None;
    }
    Recording::read_in_scope(&tables);
    Some(body.to_vec())
}

/// What [`through`] got: a body kept, or what `make` made (kept when it
/// may be).
pub(super) enum Got<T> {
    Kept(Vec<u8>),
    Made(T),
}

/// The body under `key`: kept, or made by `make` (one making at once in
/// the process), its statements recorded, and kept with `more` tables
/// when it may be ([`Keepable`]).
pub(super) async fn through<F, Fut>(
    cache: &Cache,
    key: &str,
    ttl: Duration,
    more: &[String],
    make: F,
) -> Got<Fut::Output>
where
    F: FnOnce() -> Fut,
    Fut: Future,
    Fut::Output: Keepable,
{
    if let Some(body) = kept(cache, key).await {
        return Got::Kept(body);
    }
    let _flight = cache.one_at_once(key).await;
    if let Some(body) = kept(cache, key).await {
        return Got::Kept(body);
    }
    let (made, recording) = zeste::db::record(make()).await;
    let Some(body) = made.body() else {
        return Got::Made(made);
    };
    let mut tables = recording.tables();
    for table in more {
        if !tables.contains(table) {
            tables.push(table.clone());
        }
    }
    let names: Vec<&str> = tables.iter().map(String::as_str).collect();
    let stamp = cache.stamp(&names).await;
    let mut entry = format!("{}\n{stamp}\n", tables.join(",")).into_bytes();
    entry.extend_from_slice(&body);
    cache.set(key, entry, ttl).await;
    Got::Made(made)
}

/// What a making gives: its body when it may be kept.
pub(super) trait Keepable {
    /// The body to keep, `None` for what is not kept (an error).
    fn body(&self) -> Option<Vec<u8>>;
}

/// An entry read: its tables, their stamp, its body.
fn split(bytes: &[u8]) -> Option<(Vec<String>, &str, &[u8])> {
    let first = bytes.iter().position(|b| *b == b'\n')?;
    let rest = &bytes[first + 1..];
    let second = rest.iter().position(|b| *b == b'\n')?;
    let tables = std::str::from_utf8(&bytes[..first]).ok()?;
    let stamp = std::str::from_utf8(&rest[..second]).ok()?;
    let tables = match tables {
        "" => Vec::new(),
        some => some.split(',').map(str::to_owned).collect(),
    };
    Some((tables, stamp, &rest[second + 1..]))
}
