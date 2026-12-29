//! What makes two runs one, and which runs share their slots: the
//! [`Dedupe`] and the [`Limit`] a [`Job`] declares, and the keys
//! (`Keys`) a run is queued with (and its time, [`Job::timeout`]), computed from its value when it is
//! queued and stored with it.

use std::time::Duration;

use serde_json::Value;

use super::Job;

/// Is a run absorbed by a run of the same key already queued
/// ([`Job::dedupe`])? A run already *running* never absorbs one: the new
/// run may see what the running one did not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dedupe {
    /// Every queue writes a run (the default).
    Off,
    /// One queued run per job, whatever its arguments: a nightly recount,
    /// a cache rebuilt.
    Job,
    /// One queued run per job and arguments (compared as JSON, the keys
    /// of its objects in any order).
    Args,
    /// One queued run per job and this key (`revision:42`), when some of
    /// the arguments do not matter.
    Key(String),
}

/// The key whose runs run [`Limit::max`] at a time at most, across
/// every worker ([`Job::limit`]): a run whose key has its runs running
/// waits in the queue, and spends no attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    /// The key, as written: not prefixed by the job's name, so that two
    /// jobs naming `docling` share its slots.
    pub key: String,
    /// The runs of the key that may run at once, 1 at least.
    pub max: u32,
}

impl Limit {
    /// At most `max` runs of `key` at once; `max` 0 is read as 1.
    pub fn new(key: impl Into<String>, max: u32) -> Limit {
        Limit {
            key: key.into(),
            max: max.max(1),
        }
    }
}

/// A run's keys, as `zeste_job_run` stores them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Keys {
    /// `dedupe_key`: the job's name and what follows it; `hashed`, the
    /// arguments' canonical JSON, the database hashes (md5) after it.
    pub dedupe: Option<(String, Option<String>)>,
    /// `limit_key` and `limit_max`.
    pub limit: Option<(String, i32)>,
    /// `timeout_secs`: the run's time, [`Job::timeout`].
    pub timeout: Option<Duration>,
}

/// The keys of a run of `J` of value `args`: none when `args` is not a
/// `J` (it fails when run, as it would without keys).
pub(super) fn keys_of<J: Job>(args: &Value) -> Keys {
    let Ok(job) = serde_json::from_value::<J>(args.clone()) else {
        return Keys::default();
    };
    let dedupe = match job.dedupe() {
        Dedupe::Off => None,
        Dedupe::Job => Some((J::NAME.to_owned(), None)),
        Dedupe::Args => Some((format!("{}:args:", J::NAME), Some(canonical(args)))),
        Dedupe::Key(key) => Some((format!("{}:{key}", J::NAME), None)),
    };
    let limit = job
        .limit()
        .map(|l| (l.key, i32::try_from(l.max).unwrap_or(i32::MAX)));
    Keys {
        dedupe,
        limit,
        timeout: Some(job.timeout()),
    }
}

/// The keys of a scheduled run: one queued at most per schedule (its job
/// and arguments), whatever the job's own [`Dedupe`]; its limit, the
/// job's.
pub(super) fn scheduled_keys(keys: Keys, job: &str, args: &Value) -> Keys {
    Keys {
        dedupe: Some((format!("{job}:schedule:"), Some(canonical(args)))),
        ..keys
    }
}

/// `value` as JSON text, the keys of each object sorted: two values equal
/// as JSON give one text.
pub(super) fn canonical(value: &Value) -> String {
    sorted(value).to_string()
}

/// `value` with the keys of its objects sorted, however serde_json keeps
/// them (`preserve_order` keeps them as inserted).
fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            Value::Object(
                entries
                    .into_iter()
                    .map(|(k, v)| (k.clone(), sorted(v)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}
