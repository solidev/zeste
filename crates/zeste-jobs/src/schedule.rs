//! The scheduler: [`Jobs::schedule`] queues the scheduled runs that are
//! due, once each, under an advisory lock so that one worker at a time
//! does it, a time absorbed by its schedule's run still waiting written
//! `skipped`; `due` computes a schedule's latest time to queue.

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::keys::scheduled_keys;
use super::queue::{NewRun, Queued, queue_value};
use super::{JobError, Jobs, Schedule};
use zeste::db::Db;
use zeste::prelude::SqlValue as Sql;

/// The scheduled times to queue: each schedule's latest time in
/// `(last, now]`; without `catch_up`, only one within `window` of now.
pub(super) fn due(
    cron: &croner::Cron,
    tz: &TimeZone,
    last: Timestamp,
    now: Timestamp,
    catch_up: bool,
    window: jiff::SignedDuration,
) -> Option<Timestamp> {
    let mut at = last.to_zoned_datetime(tz.clone());
    let mut latest = None;
    // Bounded: a schedule every minute over a long gap is not walked
    // minute by minute past a day's worth.
    for _ in 0..1500 {
        let Ok(next) = cron.find_next_occurrence(&at, false) else {
            break;
        };
        if next.timestamp() > now {
            break;
        }
        latest = Some(next.timestamp());
        at = next;
    }
    let latest = latest?;
    (catch_up || now - latest <= window).then_some(latest)
}

impl Jobs {
    /// Queues the scheduled runs that are due, once each: one worker at a
    /// time does it (a transaction's advisory lock), and a run per job and
    /// time is unique. Gives how many it queued.
    pub async fn schedule(&self, db: &Db) -> Result<usize, JobError> {
        if self.inner.schedules.is_empty() {
            return Ok(0);
        }
        let since = *self.inner.since.get_or_init(Timestamp::now);
        let tx = db.begin().await?;
        let locked: Vec<(bool,)> = tx
            .db()
            .query_sql(
                "SELECT pg_try_advisory_xact_lock(hashtext(current_schema() || ':zeste_jobs:schedule'))",
                &[],
            )
            .await?;
        if !locked.first().is_some_and(|l| l.0) {
            tx.rollback().await?;
            return Ok(0);
        }
        let now = Timestamp::now();
        let mut queued = 0;
        for schedule in &self.inner.schedules {
            if self.queue_due(tx.db(), schedule, since, now).await? {
                queued += 1;
            }
        }
        tx.commit().await?;
        Ok(queued)
    }

    /// Queues the run of `schedule` that is due at `now`, if any: its
    /// latest time since the last it queued, or since `since` (the first
    /// call) when it never queued one. Whether it queued one (`false` when
    /// another worker did).
    async fn queue_due(
        &self,
        db: &Db,
        schedule: &Schedule,
        since: Timestamp,
        now: Timestamp,
    ) -> Result<bool, JobError> {
        let last: Vec<(Option<Timestamp>,)> = db
            .query_sql(
                "SELECT max(scheduled_for) FROM zeste_job_run WHERE job = $1",
                &[Sql::Text(schedule.job.to_owned())],
            )
            .await?;
        // A schedule never run starts with the first call (the worker's
        // start): nothing before it is due, but every time after it is,
        // whenever the next call comes.
        let last = last.first().and_then(|l| l.0).unwrap_or(since);
        let window = jiff::SignedDuration::try_from(self.inner.poll * 10)
            .unwrap_or_default()
            .max(jiff::SignedDuration::from_mins(2));
        let Some(at) = due(
            &schedule.cron,
            &self.inner.timezone,
            last,
            now,
            self.inner.catch_up,
            window,
        ) else {
            return Ok(false);
        };
        let keys = scheduled_keys(
            self.keys(schedule.job, &schedule.args),
            schedule.job,
            &schedule.args,
        );
        let run = NewRun {
            job: schedule.job,
            args: schedule.args.clone(),
            at: now,
            priority: 0,
            scheduled: Some(at),
            keys,
        };
        match queue_value(db, run).await? {
            Queued::New(_) => {
                tracing::info!(target: "zeste::job", job = schedule.job, schedule = schedule.pattern, %at, "scheduled");
                Ok(true)
            }
            Queued::Absorbed(twin) => {
                skipped(db, schedule, at, twin).await?;
                Ok(false)
            }
            Queued::Already => Ok(false),
        }
    }
}

/// A scheduled time absorbed by the run of its schedule still waiting,
/// written as a `skipped` run: the scheduler counts from it, `jobs-runs`
/// shows it.
async fn skipped(db: &Db, schedule: &Schedule, at: Timestamp, twin: i64) -> Result<(), JobError> {
    db.execute_sql(
        "INSERT INTO zeste_job_run (job, args, run_at, scheduled_for, state, error, finished) \
         VALUES ($1, $2, $3, $3, 'skipped', $4, statement_timestamp()) ON CONFLICT DO NOTHING",
        &[
            Sql::Text(schedule.job.to_owned()),
            Sql::Json(schedule.args.clone()),
            Sql::Timestamp(at),
            Sql::Text(format!(
                "absorbed by run {twin}, of the same schedule, still waiting"
            )),
        ],
    )
    .await?;
    tracing::info!(target: "zeste::job", job = schedule.job, schedule = schedule.pattern, %at, twin, "absorbed");
    Ok(())
}
