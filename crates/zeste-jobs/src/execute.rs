//! Running one run taken: [`Jobs::execute`](super::Jobs) gives the run its
//! [`JobCtx`](super::JobCtx), bounds it by its timeout and its cancel
//! (`bounds.rs`), renews its lease
//! while it runs (`lease.rs`), and `finish` writes what it came to, an
//! [`Outcome`], with the delay before the next attempt (`backoff`), a run
//! going back to the queue absorbed by its queued twin.

use std::sync::{Arc, Mutex};
use std::time::Duration;
use zeste::db::locks::Held as _;

use jiff::Timestamp;
use serde_json::Value;

use tokio_util::sync::CancellationToken;

use super::bounds::{Bounds, bounded, judged};
use super::{Interrupt, JobCtx, JobError, Jobs, Registered, Taken};
use zeste::api::Services;
use zeste::db::Db;
use zeste::prelude::SqlValue as Sql;

/// What a run came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Done: [`Job::run`](super::Job::run) gave `Ok`.
    Done,
    /// Failed for good: no attempt left, or a failure another would only
    /// repeat; why.
    Failed(String),
    /// Queued again: an attempt left, or interrupted.
    Again(String),
    /// Not run: absorbed by a run of the same dedupe key queued, which
    /// does the work; why.
    Skipped(String),
    /// Asked to stop ([`Jobs::cancel`]): never tried again, whatever the
    /// job returned then.
    Cancelled,
}

/// As `jobs-run` prints it: `queued again: the host does not answer`.
impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Outcome::Done => write!(f, "done"),
            Outcome::Failed(why) => write!(f, "failed: {why}"),
            Outcome::Again(why) => write!(f, "queued again: {why}"),
            Outcome::Skipped(why) => write!(f, "skipped: {why}"),
            Outcome::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl Jobs {
    /// Runs `taken` and records what it came to: the run of the job
    /// registered under its name, within its timeout, stopped when
    /// `cancel` fires (after the grace), its lease renewed while it runs.
    pub(super) async fn execute(
        &self,
        db: &Db,
        services: &Services,
        taken: &Taken,
        cancel: CancellationToken,
    ) -> Result<Outcome, JobError> {
        let Some(registered) = self.inner.jobs.get(taken.job.as_str()).cloned() else {
            return Ok(Outcome::Failed(format!(
                "{}: not a job of this worker",
                taken.job
            )));
        };
        let ctx = self.context(db, services, taken, cancel.clone());
        let span = tracing::info_span!(target: "zeste::job", "job", job = taken.job, run = taken.id, attempt = taken.attempt);
        let started = std::time::Instant::now();
        let timeout = taken.timeout.unwrap_or(registered.timeout);
        let bounds = Bounds {
            timeout,
            cancel: cancel.clone(),
            grace: self.inner.cancel_grace,
            never: registered.interrupt == Interrupt::Never,
        };
        let run = bounded((registered.run)(taken.args.clone(), ctx.clone()), bounds);
        let run = tracing::Instrument::instrument(run, span);
        let ended = self.beating(db, taken.id, &cancel, run).await;
        let (outcome, note) = judged(ended, taken.attempt, registered.retries, timeout);
        if let Some(note) = note {
            ctx.note(note);
        }
        let notes = ctx.notes.held().clone();
        self.finish(db, taken, &outcome, &notes).await?;
        tracing::info!(target: "zeste::job", job = taken.job, run = taken.id, ms = started.elapsed().as_millis() as u64, outcome = ?outcome, "ran");
        Ok(outcome)
    }

    /// What a run is given: the database, the services, its id and
    /// attempt, its job's name (the registry's, `'static`).
    fn context(
        &self,
        db: &Db,
        services: &Services,
        taken: &Taken,
        cancel: CancellationToken,
    ) -> Arc<JobCtx> {
        Arc::new(JobCtx {
            db: db.clone(),
            services: services.clone(),
            run: taken.id,
            attempt: taken.attempt,
            job: self
                .inner
                .jobs
                .keys()
                .find(|k| **k == taken.job)
                .copied()
                .unwrap_or("unknown"),
            notes: Mutex::new(Vec::new()),
            cancel,
            cancel_grace: self.inner.cancel_grace,
        })
    }

    /// Writes what `taken` came to into `zeste_job_run`: its state, error
    /// and notes, the time of its next attempt, its arguments redacted
    /// once over when the job is sensitive.
    async fn finish(
        &self,
        db: &Db,
        taken: &Taken,
        outcome: &Outcome,
        notes: &[String],
    ) -> Result<(), JobError> {
        let notes = (!notes.is_empty()).then(|| notes.join("\n"));
        let (state, error, again) = match outcome {
            Outcome::Done => ("done", None, None),
            Outcome::Failed(e) => ("failed", Some(e.clone()), None),
            Outcome::Skipped(why) => ("skipped", Some(why.clone()), None),
            Outcome::Cancelled => ("cancelled", Some("cancelled".to_owned()), None),
            Outcome::Again(e) => ("queued", Some(e.clone()), Some(backoff(taken.attempt))),
        };
        let run_at = again.map_or(Sql::Null, |d| {
            Sql::Timestamp(Timestamp::now() + jiff::SignedDuration::try_from(d).unwrap_or_default())
        });
        // A sensitive job's secrets are kept only while it may run again.
        let redacted = match (again, self.inner.jobs.get(taken.job.as_str())) {
            (
                None,
                Some(Registered {
                    redacted: Some(redact),
                    ..
                }),
            ) => Some(redact(&taken.args)),
            _ => None,
        };
        // Going back to the queue while a twin of its dedupe key is queued:
        // absorbed by it (`skipped`), the twin doing the work.
        db.execute_sql(
            "WITH twin AS (SELECT min(t.id) AS id FROM zeste_job_run t, zeste_job_run r \
                WHERE r.id = $1 AND $2::text = 'queued' AND t.state = 'queued' \
                AND t.dedupe_key = r.dedupe_key AND t.id <> r.id) \
             UPDATE zeste_job_run SET \
             state = CASE WHEN twin.id IS NULL THEN $2::text ELSE 'skipped' END, \
             error = CASE WHEN twin.id IS NULL THEN $3 ELSE 'absorbed by run ' || twin.id || ', of the same key, queued' END, \
             notes = $4, lease_until = NULL, \
             finished = CASE WHEN $2::text = 'queued' AND twin.id IS NULL THEN NULL ELSE statement_timestamp() END, \
             run_at = COALESCE($5, run_at), \
             args = CASE WHEN $6 THEN $7 ELSE args END FROM twin WHERE zeste_job_run.id = $1",
            &[
                Sql::Int(taken.id),
                Sql::Text(state.to_owned()),
                error.map_or(Sql::Null, Sql::Text),
                notes.map_or(Sql::Null, Sql::Text),
                run_at,
                Sql::Bool(redacted.is_some()),
                Sql::Json(redacted.unwrap_or(Value::Null)),
            ],
        )
        .await?;
        db.wrote("zeste_job_run");
        Ok(())
    }
}

/// The delay before the next attempt after `attempt` failures.
fn backoff(attempt: i32) -> Duration {
    match attempt {
        ..=1 => Duration::from_secs(60),
        2 => Duration::from_secs(5 * 60),
        _ => Duration::from_secs(30 * 60),
    }
}
