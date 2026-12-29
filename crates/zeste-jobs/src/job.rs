//! What an application writes: a [`Job`] (its arguments are the value, its
//! work [`Job::run`]), the [`JobError`] a run fails with, the [`Interrupt`]
//! policy a worker that stops applies to it, and what a run is given,
//! [`JobCtx`]'s methods (the struct is in `jobs.rs`: `execute.rs` builds it).

use std::future::Future;
use std::time::Duration;
use zeste::db::locks::Held as _;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{Dedupe, JobCtx, Limit};
use zeste::prelude::SqlValue as Sql;

/// May a run be stopped when its worker stops (a deployment)?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interrupt {
    /// Never stopped, never run twice: a worker that stops waits for it to
    /// end, however long (within its `TIMEOUT`); a run whose worker died
    /// (killed by the orchestrator, its lease over) is marked failed, not
    /// taken again.
    Never,
    /// Waited for within the worker's grace, then stopped and queued again.
    Avoid,
    /// Stopped at once and queued again.
    Safe,
}

/// Why a run failed: a message, and whether another attempt may succeed.
#[derive(Debug, Clone, PartialEq)]
pub struct JobError {
    /// What went wrong, written into the run's `error`.
    pub message: String,
    /// Is the run tried again, while the job's `RETRIES` allow? `false`
    /// for a failure that another attempt would only repeat.
    pub retry: bool,
}

impl JobError {
    /// A failure another attempt may not have: tried again, while the
    /// job's `RETRIES` allow.
    pub fn new(message: impl Into<String>) -> Self {
        JobError {
            message: message.into(),
            retry: true,
        }
    }

    /// The run was asked to stop ([`Jobs::cancel`](super::Jobs::cancel)):
    /// what [`JobChild::wait`](super::JobChild::wait) gives then. Never
    /// tried again.
    pub fn cancelled() -> Self {
        JobError::fatal("cancelled")
    }

    /// A failure another attempt would only repeat (arguments that cannot
    /// be read, a message refused for good): marked failed at once,
    /// whatever `RETRIES` says.
    pub fn fatal(message: impl Into<String>) -> Self {
        JobError {
            message: message.into(),
            retry: false,
        }
    }
}

impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl<E: std::error::Error> From<E> for JobError {
    fn from(e: E) -> Self {
        JobError::new(e.to_string())
    }
}

/// A job: its arguments are the value, its work [`Job::run`].
pub trait Job: Serialize + DeserializeOwned + Send + Sync + 'static {
    /// Its name in the queue and the log: `structures.update_relations`.
    const NAME: &'static str;
    /// One run at a time, across every worker: the default of
    /// [`Job::limit`], `Limit::new(NAME, 1)`. A run queued while another
    /// runs waits for it.
    const EXCLUSIVE: bool = false;
    /// How long a run may take (an hour by default): over it, the run's
    /// future is dropped and it counts as a failure. The default of
    /// [`Job::timeout`].
    const TIMEOUT: Duration = Duration::from_secs(3600);
    /// Runs again after a failure, this many times.
    const RETRIES: u32 = 0;
    /// What a worker that stops does to a run of it ([`Interrupt::Safe`]
    /// by default: stopped and queued again).
    const INTERRUPT: Interrupt = Interrupt::Safe;
    /// Its arguments hold secrets (a sign-in code, a password): once its
    /// run is over (done, or failed for good), they are replaced by
    /// [`Job::redacted`] in `zeste_job_run`. Kept while attempts remain.
    const SENSITIVE: bool = false;
    /// Is a run absorbed by a run of the same key already queued? Every
    /// queue writes a run by default ([`Dedupe::Off`]). Computed when the
    /// run is queued, and stored with it.
    fn dedupe(&self) -> Dedupe {
        Dedupe::Off
    }
    /// The key whose runs run N at a time at most: none by default, one
    /// run of the job at a time when [`Job::EXCLUSIVE`]. Computed when the
    /// run is queued, and stored with it.
    fn limit(&self) -> Option<Limit> {
        Self::EXCLUSIVE.then(|| Limit::new(Self::NAME, 1))
    }
    /// How long this run may take, from its arguments (800 pages take
    /// longer than 8): [`Job::TIMEOUT`] by default. Computed when the run
    /// is queued, and stored with it: a run keeps the time it was queued
    /// with.
    fn timeout(&self) -> Duration {
        Self::TIMEOUT
    }
    /// The work, called by a worker with the run's context: `Err` fails
    /// the run (tried again while [`Job::RETRIES`] allow).
    fn run(self, ctx: &JobCtx) -> impl Future<Output = Result<(), JobError>> + Send;
    /// What is kept of the arguments of a [`Job::SENSITIVE`] job once its
    /// run is over: nothing by default.
    fn redacted(args: &Value) -> Value {
        let _ = args;
        Value::Null
    }
}

impl JobCtx {
    /// A line of the run's log.
    pub fn note(&self, note: impl Into<String>) {
        self.notes.held().push(note.into());
    }

    /// Ready when the run is asked to stop ([`Jobs::cancel`](super::Jobs::cancel)):
    /// to `select!` on beside the work, then stop cleanly. A run that does
    /// not end within [`Jobs::cancel_grace`](super::Jobs::cancel_grace) is
    /// dropped (never, for [`Interrupt::Never`]); it ends `cancelled`,
    /// whatever it returns.
    pub fn cancelled(&self) -> impl Future<Output = ()> + Send + '_ {
        self.cancel.cancelled()
    }

    /// Is the run asked to stop? For a loop that checks between its steps.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// The service of type `T`, as a request's `Ctx` has it.
    pub fn service<T: std::any::Any + Send + Sync>(&self) -> Option<&T> {
        self.services.get()
    }

    /// The job's state across runs (the last id an import read, say).
    pub async fn state<T: DeserializeOwned>(&self) -> Result<Option<T>, JobError> {
        let rows: Vec<(Value,)> = self
            .db
            .query_sql(
                "SELECT value FROM zeste_job_state WHERE job = $1",
                &[Sql::Text(self.job.to_owned())],
            )
            .await?;
        Ok(match rows.into_iter().next() {
            Some((value,)) => Some(serde_json::from_value(value)?),
            None => None,
        })
    }

    /// Keeps `state` as the job's state across runs, for the next to read
    /// with [`JobCtx::state`].
    pub async fn set_state<T: Serialize>(&self, state: &T) -> Result<(), JobError> {
        self.db
            .execute_sql(
                "INSERT INTO zeste_job_state (job, value, updated) VALUES ($1, $2, statement_timestamp()) \
                 ON CONFLICT (job) DO UPDATE SET value = EXCLUDED.value, updated = statement_timestamp()",
                &[
                    Sql::Text(self.job.to_owned()),
                    Sql::Json(serde_json::to_value(state)?),
                ],
            )
            .await?;
        Ok(())
    }
}
