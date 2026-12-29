//! Queueing a run: [`Jobs::queue`] and [`Jobs::queue_at`] from an
//! application (through a request's transaction), `queue_value`, the
//! `INSERT` every way of queueing ends in (the scheduler's too), a run
//! absorbed by its queued twin ([`Dedupe`](super::Dedupe)), and the
//! arguments `jobs-run` and `jobs-queue` read from the command line.

use jiff::Timestamp;
use serde_json::Value;

use super::keys::{Keys, keys_of};
use super::{Job, JobError, Jobs};
use zeste::db::Db;
use zeste::prelude::SqlValue as Sql;

impl Jobs {
    /// Queues a run of `job` now, through `db` (a request's transaction).
    /// Gives the id of the run that will do the work: the run written, or,
    /// when the job's [`Job::dedupe`] finds one of its key queued, that
    /// one's.
    pub async fn queue<J: Job>(&self, db: &Db, job: J) -> Result<i64, JobError> {
        self.queue_at(db, job, Timestamp::now(), 0).await
    }

    /// The same, at a time, with a priority (higher first). A run of the
    /// same dedupe key queued already is moved to the earlier time and the
    /// higher priority of the two.
    pub async fn queue_at<J: Job>(
        &self,
        db: &Db,
        job: J,
        at: Timestamp,
        priority: i32,
    ) -> Result<i64, JobError> {
        if !self.inner.jobs.contains_key(J::NAME) {
            return Err(JobError::new(format!(
                "{}: not a job of the application (Jobs::job)",
                J::NAME
            )));
        }
        let args = serde_json::to_value(&job)?;
        let run = NewRun {
            job: J::NAME,
            keys: keys_of::<J>(&args),
            args,
            at,
            priority,
            scheduled: None,
        };
        Ok(queue_value(db, run).await?.id())
    }

    /// The keys of a run of the job `name` of value `args`: none for a
    /// job this process does not know.
    pub(super) fn keys(&self, name: &str, args: &Value) -> Keys {
        self.inner
            .jobs
            .get(name)
            .map_or_else(Keys::default, |job| (job.keys)(args))
    }

    /// The arguments of `jobs-run` and `jobs-queue`: the JSON given, or,
    /// without one, what the job reads as none (`null`, `{}`).
    pub(super) fn arguments(&self, name: &str, given: Option<&String>) -> Result<Value, String> {
        let Some(job) = self.inner.jobs.get(name) else {
            return Err(format!("{name}: no such job"));
        };
        match given {
            Some(json) => serde_json::from_str(json).map_err(|e| e.to_string()),
            None => {
                (job.no_args)().ok_or_else(|| format!("{name} needs arguments: give them as JSON"))
            }
        }
    }

    /// The state of a run: `queued`, `running`, `done`, `failed`, `skipped`,
    /// `cancelled`.
    pub async fn state_of(&self, db: &Db, run: i64) -> Result<Option<String>, JobError> {
        let rows: Vec<(String,)> = db
            .query_sql(
                "SELECT state FROM zeste_job_run WHERE id = $1",
                &[Sql::Int(run)],
            )
            .await?;
        Ok(rows.into_iter().next().map(|r| r.0))
    }
}

/// What queueing a run came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Queued {
    /// A run written: its id.
    New(i64),
    /// Absorbed by the queued run of the same dedupe key: its id (moved to
    /// the earlier time and the higher priority of the two).
    Absorbed(i64),
    /// Its schedule's time was already queued.
    Already,
}

impl Queued {
    /// The id of the run that will do the work; 0 for a time already
    /// queued.
    pub(super) fn id(self) -> i64 {
        match self {
            Queued::New(id) | Queued::Absorbed(id) => id,
            Queued::Already => 0,
        }
    }
}

/// A run to queue: its job, its value, when, how urgent, its schedule's
/// time, its keys.
pub(super) struct NewRun<'a> {
    pub job: &'a str,
    pub args: Value,
    pub at: Timestamp,
    pub priority: i32,
    pub scheduled: Option<Timestamp>,
    pub keys: Keys,
}

/// The `INSERT` of a run, every way of queueing one ends in. A run whose
/// dedupe key is queued already is absorbed by it; the twin taken by a
/// worker in between, the insert is tried again.
pub(super) async fn queue_value(db: &Db, run: NewRun<'_>) -> Result<Queued, JobError> {
    for _ in 0..3 {
        if let Some(id) = insert(db, &run).await? {
            db.wrote("zeste_job_run");
            return Ok(Queued::New(id));
        }
        if run.keys.dedupe.is_none() {
            return Ok(Queued::Already);
        }
        if let Some(id) = absorb(db, &run).await? {
            db.wrote("zeste_job_run");
            return Ok(Queued::Absorbed(id));
        }
    }
    Err(JobError::new(format!(
        "{}: its queued twin kept being taken while it was queued",
        run.job
    )))
}

/// The row written; `None` on a conflict: its schedule's time queued, or
/// a run of its dedupe key queued.
async fn insert(db: &Db, run: &NewRun<'_>) -> Result<Option<i64>, JobError> {
    let (dedupe, hashed) = run.keys.dedupe.clone().unzip();
    let (limit_key, limit_max) = run.keys.limit.clone().unzip();
    let rows: Vec<(i64,)> = db
        .query_sql(
            "INSERT INTO zeste_job_run (job, args, run_at, priority, scheduled_for, dedupe_key, limit_key, limit_max, timeout_secs) \
             VALUES ($1, $2, $3, $4, $5, $6 || COALESCE(md5($7), ''), $8, $9, $10) \
             ON CONFLICT DO NOTHING RETURNING id",
            &[
                Sql::Text(run.job.to_owned()),
                Sql::Json(run.args.clone()),
                Sql::Timestamp(run.at),
                Sql::Int(i64::from(run.priority)),
                run.scheduled.map_or(Sql::Null, Sql::Timestamp),
                dedupe.map_or(Sql::Null, Sql::Text),
                hashed.flatten().map_or(Sql::Null, Sql::Text),
                limit_key.map_or(Sql::Null, Sql::Text),
                limit_max.map_or(Sql::Null, |m| Sql::Int(i64::from(m))),
                run.keys
                    .timeout
                    .map_or(Sql::Null, |t| Sql::Float(t.as_secs_f64())),
            ],
        )
        .await?;
    Ok(rows.first().map(|r| r.0))
}

/// The queued run of `run`'s dedupe key, moved to the earlier time and
/// the higher priority: its id; `None` when there is none (taken since).
async fn absorb(db: &Db, run: &NewRun<'_>) -> Result<Option<i64>, JobError> {
    let Some((dedupe, hashed)) = run.keys.dedupe.clone() else {
        return Ok(None);
    };
    let rows: Vec<(i64,)> = db
        .query_sql(
            "UPDATE zeste_job_run SET run_at = least(run_at, $3), priority = greatest(priority, $4) \
             WHERE state = 'queued' AND dedupe_key = $1 || COALESCE(md5($2), '') RETURNING id",
            &[
                Sql::Text(dedupe),
                hashed.map_or(Sql::Null, Sql::Text),
                Sql::Timestamp(run.at),
                Sql::Int(i64::from(run.priority)),
            ],
        )
        .await?;
    Ok(rows.first().map(|r| r.0))
}
