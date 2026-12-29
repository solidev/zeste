//! The worker: [`Jobs::work`] and [`Jobs::work_until`] take runs (`take`:
//! `FOR UPDATE SKIP LOCKED`, under a lease, within their limit) and run them `concurrency` at a
//! time until stopped, then interrupt or wait for each by its
//! [`Interrupt`](super::Interrupt); [`Jobs::run_pending`] runs the due ones
//! in this process, for a test.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::{Notify, OwnedSemaphorePermit};
use tokio::task::JoinHandle;

use tokio_util::sync::CancellationToken;

use super::{Interrupt, JobError, Jobs, Outcome, Taken};
use zeste::api::Services;
use zeste::db::Db;
use zeste::prelude::SqlValue as Sql;

/// A run a worker started.
struct Running {
    /// Its task.
    handle: JoinHandle<()>,
    /// How it may be stopped when the worker stops.
    interrupt: Interrupt,
    /// Its id.
    id: i64,
    /// Fired when it is asked to stop ([`Jobs::cancel`]).
    cancel: CancellationToken,
}

impl Jobs {
    /// Runs every due run once, in this process, one after the other:
    /// for a test, or a command. Gives what each came to.
    pub async fn run_pending(
        &self,
        db: &Db,
        services: &Services,
    ) -> Result<Vec<(String, Outcome)>, JobError> {
        let mut done = Vec::new();
        while let Some(taken) = self.take(db, "run_pending", &[]).await? {
            let outcome = self
                .execute(db, services, &taken, CancellationToken::new())
                .await?;
            done.push((taken.job.clone(), outcome));
        }
        Ok(done)
    }

    /// A worker: takes runs until stopped (SIGTERM, Ctrl-C), `concurrency`
    /// at a time, and queues the scheduled ones.
    pub async fn work(
        &self,
        db: Db,
        services: Services,
        concurrency: usize,
        only: Vec<String>,
    ) -> Result<(), JobError> {
        let signal = async {
            #[cfg(unix)]
            if let Ok(mut term) =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
                return;
            }
            let _ = tokio::signal::ctrl_c().await;
        };
        self.work_until(db, services, concurrency, only, signal)
            .await
    }

    /// The same, until `stop_when` is ready: for a test, or a process that
    /// stops its worker itself.
    pub async fn work_until(
        &self,
        db: Db,
        services: Services,
        concurrency: usize,
        only: Vec<String>,
        stop_when: impl Future<Output = ()> + Send + 'static,
    ) -> Result<(), JobError> {
        let worker = worker_name();
        let slots = Arc::new(tokio::sync::Semaphore::new(concurrency.max(1)));
        let (stop, stopping) = stop_on(stop_when);
        tracing::info!(target: "zeste::job", worker, concurrency, "working");
        let mut running: Vec<Running> = Vec::new();
        let mut last_schedule = std::time::Instant::now() - Duration::from_secs(3600);
        let mut last_watch = std::time::Instant::now();
        while !stopping.load(Ordering::SeqCst) {
            running.retain(|run| !run.handle.is_finished());
            if !running.is_empty() && last_watch.elapsed() >= self.inner.poll {
                self.watch_cancels(&db, &worker, &running).await;
                last_watch = std::time::Instant::now();
            }
            if last_schedule.elapsed() >= Duration::from_secs(20) {
                if let Err(error) = self.schedule(&db).await {
                    tracing::warn!(target: "zeste::job", %error, "scheduling failed");
                }
                last_schedule = std::time::Instant::now();
            }
            let Ok(permit) = slots.clone().try_acquire_owned() else {
                self.idle(&stop).await;
                continue;
            };
            match self.take(&db, &worker, &only).await {
                Ok(Some(taken)) => running.push(self.spawn(&db, &services, taken, permit)),
                Ok(None) => {
                    drop(permit);
                    self.idle(&stop).await;
                }
                Err(error) => {
                    drop(permit);
                    tracing::warn!(target: "zeste::job", %error, "taking a run failed");
                    tokio::time::sleep(self.inner.poll * 5).await;
                }
            }
        }
        tracing::info!(target: "zeste::job", worker, running = running.len(), "stopping");
        self.stop_runs(&db, running).await;
        Ok(())
    }

    /// Waits for the next look for a run: the poll's delay, or less when
    /// the worker is told to stop.
    async fn idle(&self, stop: &Notify) {
        tokio::select! {
            _ = tokio::time::sleep(self.inner.poll) => {}
            _ = stop.notified() => {}
        }
    }

    /// Runs `taken` in a task of its own, which holds its slot (`permit`)
    /// until the run is recorded.
    fn spawn(
        &self,
        db: &Db,
        services: &Services,
        taken: Taken,
        permit: OwnedSemaphorePermit,
    ) -> Running {
        let interrupt = self
            .inner
            .jobs
            .get(taken.job.as_str())
            .map_or(Interrupt::Safe, |r| r.interrupt);
        let id = taken.id;
        let cancel = CancellationToken::new();
        let (jobs, db, services) = (self.clone(), db.clone(), services.clone());
        let token = cancel.clone();
        let handle = tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = jobs.execute(&db, &services, &taken, token).await {
                tracing::error!(target: "zeste::job", %error, run = taken.id, "a run failed to be recorded");
            }
        });
        Running {
            handle,
            interrupt,
            id,
            cancel,
        }
    }

    /// The runs of `worker` asked to stop ([`Jobs::cancel`]) told so: one
    /// query for all of them, once per poll while it has some.
    async fn watch_cancels(&self, db: &Db, worker: &str, running: &[Running]) {
        let asked: Result<Vec<(i64,)>, _> = db
            .query_sql(
                "SELECT id FROM zeste_job_run WHERE worker = $1 AND state = 'running' \
                 AND cancel_requested IS NOT NULL",
                &[Sql::Text(worker.to_owned())],
            )
            .await;
        let asked = match asked {
            Ok(asked) => asked,
            Err(error) => {
                tracing::warn!(target: "zeste::job", %error, "reading the cancelled runs failed");
                return;
            }
        };
        for run in running {
            if asked.iter().any(|a| a.0 == run.id) && !run.cancel.is_cancelled() {
                tracing::info!(target: "zeste::job", run = run.id, "asked to stop");
                run.cancel.cancel();
            }
        }
    }

    /// Stopping: the runs that may be interrupted are, and queued again;
    /// the others are waited for, within the grace.
    async fn stop_runs(&self, db: &Db, running: Vec<Running>) {
        let deadline = tokio::time::Instant::now() + self.inner.grace;
        for Running {
            handle,
            interrupt,
            id,
            ..
        } in running
        {
            match interrupt {
                Interrupt::Safe => handle.abort(),
                // However long it takes: its TIMEOUT bounds it.
                Interrupt::Never => {
                    let _ = handle.await;
                    continue;
                }
                Interrupt::Avoid => {
                    if tokio::time::timeout_at(deadline, handle).await.is_ok() {
                        continue;
                    }
                }
            }
            let _ = db.execute_sql(REQUEUE, &[Sql::Int(id)]).await;
        }
    }

    /// Takes the next due run of the jobs `only` names (every job when
    /// empty) for `worker`, under a lease; `None` when there is none. A
    /// run whose limit key has its runs running is passed over. One take
    /// at a time across the workers (a transaction's advisory lock), so
    /// that two never count the same free slot.
    async fn take(
        &self,
        db: &Db,
        worker: &str,
        only: &[String],
    ) -> Result<Option<Taken>, JobError> {
        let names: Vec<String> = match only.is_empty() {
            true => self.inner.jobs.keys().map(|k| (*k).to_owned()).collect(),
            false => only.to_vec(),
        };
        self.cancel_left(db).await?;
        self.fail_lost(db, &names).await?;
        let tx = db.begin().await?;
        tx.db()
            .execute_sql(
                "SELECT pg_advisory_xact_lock(hashtext(current_schema() || ':zeste_jobs:take'))",
                &[],
            )
            .await?;
        let rows: Vec<(i64, String, Value, i32, Option<f64>)> = tx
            .db()
            .query_sql(
                TAKE,
                &[
                    Sql::Text(worker.to_owned()),
                    Sql::TextArray(names),
                    Sql::Float(self.lease_secs()),
                ],
            )
            .await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .next()
            .map(|(id, job, args, attempt, timeout)| Taken {
                id,
                job,
                args,
                attempt,
                timeout: timeout.and_then(|t| Duration::try_from_secs_f64(t).ok()),
            }))
    }

    /// A Never run whose lease is over lost its worker (killed): it is
    /// failed, not run a second time.
    async fn fail_lost(&self, db: &Db, names: &[String]) -> Result<(), JobError> {
        let never: Vec<String> = names
            .iter()
            .filter(|name| {
                self.inner
                    .jobs
                    .get(name.as_str())
                    .is_some_and(|job| job.interrupt == Interrupt::Never)
            })
            .cloned()
            .collect();
        if !never.is_empty() {
            db.execute_sql(
                "UPDATE zeste_job_run SET state = 'failed', lease_until = NULL, finished = statement_timestamp(), \
                 error = 'interrupted: its worker stopped before it ended (Interrupt::Never)' \
                 WHERE state = 'running' AND lease_until < statement_timestamp() AND job = ANY($1)",
                &[Sql::TextArray(never)],
            )
            .await?;
        }
        Ok(())
    }
}

/// The take: the first due run not asked to stop (by priority, then time) of the jobs
/// named, queued or lost by its worker (its lease over), whose limit key
/// has fewer runs running (their lease not over) than its limit; marked
/// running under a lease.
const TAKE: &str = "UPDATE zeste_job_run SET state = 'running', attempt = attempt + 1, worker = $1, \
    lease_until = statement_timestamp() + make_interval(secs => $3), started = statement_timestamp() \
    WHERE id = (SELECT r.id FROM zeste_job_run r \
       WHERE r.job = ANY($2) AND r.cancel_requested IS NULL AND ((r.state = 'queued' AND r.run_at <= statement_timestamp()) \
          OR (r.state = 'running' AND r.lease_until < statement_timestamp())) \
       AND (r.limit_key IS NULL OR (SELECT count(*) FROM zeste_job_run x \
          WHERE x.state = 'running' AND x.limit_key = r.limit_key AND x.id <> r.id \
          AND x.lease_until >= statement_timestamp()) < r.limit_max) \
       ORDER BY r.priority DESC, r.run_at, r.id LIMIT 1 FOR UPDATE SKIP LOCKED) \
    RETURNING id, job, args, attempt, timeout_secs";

/// A run interrupted by its worker stopping, back in the queue; absorbed
/// (`skipped`) when a twin of its dedupe key is queued meanwhile.
const REQUEUE: &str = "WITH twin AS (SELECT min(t.id) AS id FROM zeste_job_run t, zeste_job_run r \
       WHERE r.id = $1 AND t.state = 'queued' AND t.dedupe_key = r.dedupe_key AND t.id <> r.id) \
    UPDATE zeste_job_run SET attempt = attempt - 1, lease_until = NULL, \
    state = CASE WHEN twin.id IS NULL THEN 'queued' ELSE 'skipped' END, \
    finished = CASE WHEN twin.id IS NULL THEN NULL ELSE statement_timestamp() END, \
    error = CASE WHEN twin.id IS NULL THEN 'interrupted by a worker stopping' \
       ELSE 'interrupted by a worker stopping; absorbed by run ' || twin.id || ', of the same key, queued' END \
    FROM twin WHERE zeste_job_run.id = $1 AND zeste_job_run.state = 'running'";

/// The worker's name in `zeste_job_run`: the host's, and the process's id.
fn worker_name() -> String {
    format!(
        "{}:{}",
        std::env::var("HOSTNAME").unwrap_or_else(|_| "worker".to_owned()),
        std::process::id()
    )
}

/// A task that waits for `stop_when`, then marks the worker stopping and
/// wakes it.
fn stop_on(stop_when: impl Future<Output = ()> + Send + 'static) -> (Arc<Notify>, Arc<AtomicBool>) {
    let stop = Arc::new(Notify::new());
    let stopping = Arc::new(AtomicBool::new(false));
    {
        let (stop, stopping) = (stop.clone(), stopping.clone());
        tokio::spawn(async move {
            stop_when.await;
            stopping.store(true, Ordering::SeqCst);
            stop.notify_waiters();
        });
    }
    (stop, stopping)
}
