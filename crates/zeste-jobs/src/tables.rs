//! The plugin's tables, `zeste_job_run` (the queue and the run log, one
//! [`RunRow`] per run) and `zeste_job_state` (a job's state across its runs),
//! their migrations' domain, and [`prune`], which `jobs-prune` calls.

use jiff::Timestamp;

use zeste::db::Db;
use zeste::migrations::Domain;
use zeste::prelude::{Json, Model, SqlValue as Sql};

/// A run, queued or done: `zeste_job_run`.
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_job_run")]
#[index(on(state, run_at))]
#[unique(on(job, scheduled_for))]
#[unique(
    on(dedupe_key),
    where = "state = 'queued'",
    index,
    name = "zeste_job_run_dedupe_queued_idx",
    variant = DedupeQueued
)]
#[index(
    name = "zeste_job_run_limit_running_idx",
    sql = "(limit_key) WHERE state = 'running'"
)]
pub struct RunRow {
    /// The run's id ([`JobCtx::run`](super::JobCtx::run)).
    pub id: i64,
    /// The job's [`Job::NAME`](super::Job::NAME).
    #[column(max_length = 200, index)]
    pub job: String,
    /// The job's value, as JSON; redacted once over for a sensitive job.
    pub args: Json,
    /// When it may run.
    pub run_at: Timestamp,
    /// The time of the schedule that queued it: one run per job and time.
    pub scheduled_for: Option<Timestamp>,
    /// Higher first, among the runs due.
    #[column(db_default = "0")]
    pub priority: i32,
    /// `queued`, `running`, `done`, `failed`, `skipped`, `cancelled`.
    #[column(max_length = 10, db_default = "'queued'")]
    pub state: String,
    /// The attempts taken so far.
    #[column(db_default = "0")]
    pub attempt: i32,
    /// The worker that took it last (`host:pid`, `jobs-run`).
    #[column(max_length = 100)]
    pub worker: Option<String>,
    /// While running: when another worker may take it (its worker died).
    pub lease_until: Option<Timestamp>,
    /// When its last attempt started.
    pub started: Option<Timestamp>,
    /// When it ended, once over.
    pub finished: Option<Timestamp>,
    /// Why its last attempt failed, or why it was skipped.
    pub error: Option<String>,
    /// The lines of [`JobCtx::note`](super::JobCtx::note).
    pub notes: Option<String>,
    /// When it was queued.
    #[column(db_default = "now()")]
    pub created: Timestamp,
    /// What makes two runs one ([`Job::dedupe`](super::Job::dedupe)),
    /// prefixed by the job's name: a second run of the same key is not
    /// queued while one is.
    #[column(max_length = 300)]
    pub dedupe_key: Option<String>,
    /// The key whose runs run [`RunRow::limit_max`] at a time at most
    /// ([`Job::limit`](super::Job::limit)).
    #[column(max_length = 200)]
    pub limit_key: Option<String>,
    /// How many runs of [`RunRow::limit_key`] may run at once.
    pub limit_max: Option<i32>,
    /// When [`Jobs::cancel`](super::Jobs::cancel) asked a running run to
    /// stop: its worker tells the job, then drops it after the grace.
    pub cancel_requested: Option<Timestamp>,
    /// How long the run may take, in seconds ([`Job::timeout`](super::Job::timeout)),
    /// computed when it is queued; the job's `TIMEOUT` when empty.
    pub timeout_secs: Option<f64>,
}

/// A job's state across its runs: `zeste_job_state`.
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_job_state")]
pub struct StateRow {
    /// The row's id.
    pub id: i64,
    /// The job's [`Job::NAME`](super::Job::NAME): one state per job.
    #[column(max_length = 200, unique)]
    pub job: String,
    /// What [`JobCtx::set_state`](super::JobCtx::set_state) kept, as JSON.
    pub value: Json,
    /// When it was last set.
    pub updated: Timestamp,
}

/// The domain `zeste_jobs`: its two tables and their migrations, which the
/// plugin installs.
pub fn migrations() -> Domain {
    Domain::embedded(
        "zeste_jobs",
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations/jobs"),
        include!("../migrations/jobs/embedded.rs"),
        vec![
            zeste::schema::Table::of::<RunRow>(),
            zeste::schema::Table::of::<StateRow>(),
        ],
    )
}

/// Deletes the finished runs older than `days`.
pub async fn prune(db: &Db, days: i64) -> Result<u64, zeste::db::Error> {
    db.execute_sql(
        "DELETE FROM zeste_job_run WHERE state IN ('done', 'failed', 'skipped', 'cancelled') AND finished < statement_timestamp() - make_interval(days => $1)",
        &[Sql::Int(days)],
    )
    .await
}
