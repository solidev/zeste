//! Cancelling a run: [`Jobs::cancel`] ends a queued run at once
//! (`cancelled`) and asks a running one to stop (its `cancel_requested`
//! set), what it came to said by a [`Cancel`]. The worker that runs it
//! sees the request (`worker.rs`), tells the job through its
//! [`JobCtx`](super::JobCtx) and drops it after [`Jobs::cancel_grace`]
//! (`bounds.rs`); a run asked that no worker runs any more (put back in
//! the queue, or lost) is cancelled at the next take (`cancel_left`).

use std::time::Duration;

use serde_json::Value;

use super::{JobError, Jobs};
use zeste::db::Db;
use zeste::prelude::SqlValue as Sql;

/// What [`Jobs::cancel`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cancel {
    /// It was queued: `cancelled` now, never taken.
    Cancelled,
    /// It is running: asked to stop. Its worker tells the job within a
    /// poll, and drops it after the grace; it ends `cancelled`.
    Asked,
    /// It was over already (done, failed, skipped, cancelled): nothing
    /// done.
    Over,
}

impl Jobs {
    /// Cancels the run `run`: a queued one at once, a running one asked
    /// to stop ([`Cancel`]). One `UPDATE`, through `db`: inside a
    /// request's transaction, it holds only if the transaction commits.
    /// Who may cancel a run is the application's to check first.
    pub async fn cancel(&self, db: &Db, run: i64) -> Result<Cancel, JobError> {
        let rows: Vec<(String, String, Value)> = db.query_sql(CANCEL, &[Sql::Int(run)]).await?;
        let Some((state, job, args)) = rows.into_iter().next() else {
            return self.not_cancelled(db, run).await;
        };
        db.wrote("zeste_job_run");
        if state != "cancelled" {
            return Ok(Cancel::Asked);
        }
        self.redact(db, run, &job, &args).await?;
        Ok(Cancel::Cancelled)
    }

    /// The run `run` was neither queued nor running: over, or not there.
    async fn not_cancelled(&self, db: &Db, run: i64) -> Result<Cancel, JobError> {
        match self.state_of(db, run).await? {
            Some(_) => Ok(Cancel::Over),
            None => Err(JobError::fatal(format!("run {run}: no such run"))),
        }
    }

    /// A sensitive job's arguments replaced by what it keeps of them, its
    /// run being over.
    async fn redact(&self, db: &Db, run: i64, job: &str, args: &Value) -> Result<(), JobError> {
        let Some(redact) = self.inner.jobs.get(job).and_then(|j| j.redacted) else {
            return Ok(());
        };
        db.execute_sql(
            "UPDATE zeste_job_run SET args = $2 WHERE id = $1",
            &[Sql::Int(run), Sql::Json(redact(args))],
        )
        .await?;
        Ok(())
    }

    /// The runs asked to stop that no worker runs any more, cancelled: put
    /// back in the queue (a worker stopped, an attempt failed after the
    /// request) or lost by their worker (its lease over).
    pub(super) async fn cancel_left(&self, db: &Db) -> Result<(), JobError> {
        let rows: Vec<(i64, String, Value)> = db.query_sql(CANCEL_LEFT, &[]).await?;
        for (run, job, args) in &rows {
            self.redact(db, *run, job, args).await?;
        }
        if !rows.is_empty() {
            db.wrote("zeste_job_run");
        }
        Ok(())
    }

    /// How long a run asked to stop ([`Jobs::cancel`]) is given to end by
    /// itself before it is dropped (10 s); a child process of
    /// [`JobCtx::command`](super::JobCtx::command) is given as long
    /// between its `SIGTERM` and its `SIGKILL`.
    pub fn cancel_grace(self, grace: Duration) -> Jobs {
        self.change(|inner| {
            inner.cancel_grace = grace;
            inner.settings.push("cancel_grace");
        })
    }
}

/// A queued run cancelled, a running one asked to stop: its state after,
/// `cancelled` or `running`, its job and its arguments; no row for a run
/// over or not there.
const CANCEL: &str = "UPDATE zeste_job_run SET \
    state = CASE WHEN state = 'queued' THEN 'cancelled' ELSE state END, \
    finished = CASE WHEN state = 'queued' THEN statement_timestamp() ELSE finished END, \
    error = CASE WHEN state = 'queued' THEN 'cancelled' ELSE error END, \
    cancel_requested = COALESCE(cancel_requested, statement_timestamp()) \
    WHERE id = $1 AND state IN ('queued', 'running') RETURNING state, job, args";

/// The runs asked to stop left queued, or lost by their worker: cancelled.
const CANCEL_LEFT: &str = "UPDATE zeste_job_run SET state = 'cancelled', lease_until = NULL, \
    finished = statement_timestamp(), error = 'cancelled' \
    WHERE cancel_requested IS NOT NULL AND (state = 'queued' \
       OR (state = 'running' AND lease_until < statement_timestamp())) \
    RETURNING id, job, args";

/// The default of [`Jobs::cancel_grace`].
pub(super) const CANCEL_GRACE: Duration = Duration::from_secs(10);
