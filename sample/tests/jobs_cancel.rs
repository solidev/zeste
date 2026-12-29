//! Cancelling a run: a queued one at once, a running one asked to stop
//! (`Jobs::cancel`, `jobs-cancel`); a run's time from its arguments
//! (`Job::timeout`).

use zeste::testing::Test;

use std::time::Duration;

use serde::{Deserialize, Serialize};
use zeste::jobs::{Cancel, Interrupt, Job, JobCtx, JobError, Jobs};
use zeste::prelude::Db;

/// Does nothing: it is cancelled before it runs.
#[derive(Serialize, Deserialize)]
struct Idle;

impl Job for Idle {
    const NAME: &'static str = "test.idle";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

/// Stops when asked: `Ok`, or an error when `fails`.
#[derive(Serialize, Deserialize)]
struct Heeds {
    fails: bool,
}

impl Job for Heeds {
    const NAME: &'static str = "test.heeds";
    const RETRIES: u32 = 3;
    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        ctx.cancelled().await;
        ctx.note(format!("asked: {}", ctx.is_cancelled()));
        match self.fails {
            true => Err(JobError::new("interrupted half-way")),
            false => Ok(()),
        }
    }
}

/// Does not listen: dropped after the grace.
#[derive(Serialize, Deserialize)]
struct Deaf;

impl Job for Deaf {
    const NAME: &'static str = "test.deaf";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_secs(30)).await;
        Ok(())
    }
}

/// Never interrupted: asked, it still runs to its end.
#[derive(Serialize, Deserialize)]
struct Patient;

impl Job for Patient {
    const NAME: &'static str = "test.patient";
    const INTERRUPT: Interrupt = Interrupt::Never;
    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_millis(600)).await;
        ctx.note("ended");
        Ok(())
    }
}

/// Pages to read, 50 ms each: its time from its arguments.
#[derive(Serialize, Deserialize)]
struct Pages {
    pages: u64,
}

impl Job for Pages {
    const NAME: &'static str = "test.pages";
    fn timeout(&self) -> Duration {
        Duration::from_millis(50 * self.pages)
    }
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_millis(200)).await;
        Ok(())
    }
}

fn jobs() -> Jobs {
    sample::jobs::jobs()
        .job::<Idle>()
        .job::<Pages>()
        .job::<Heeds>()
        .job::<Deaf>()
        .job::<Patient>()
}

fn app() -> zeste::Application {
    sample::bare_app().with(jobs())
}

/// A queued run, cancelled: `cancelled` at once, never taken; cancelled
/// again, or once done, nothing is done.
#[zeste::test(seed = "../seed.sql", app = app())]
async fn a_queued_run_is_cancelled_at_once(t: Test) {
    let jobs = t.jobs().jobs().clone();
    let id = jobs.queue(&t.db, Idle).await.unwrap();
    assert_eq!(jobs.cancel(&t.db, id).await.unwrap(), Cancel::Cancelled);
    assert_eq!(
        jobs.state_of(&t.db, id).await.unwrap().as_deref(),
        Some("cancelled")
    );
    assert!(t.jobs().run_all().await.is_empty(), "never taken");
    assert_eq!(jobs.cancel(&t.db, id).await.unwrap(), Cancel::Over);
    let done = jobs.queue(&t.db, Idle).await.unwrap();
    t.jobs().run_all().await;
    assert_eq!(jobs.cancel(&t.db, done).await.unwrap(), Cancel::Over);
    let error = jobs.cancel(&t.db, 999_999).await.unwrap_err();
    assert_eq!(error.message, "run 999999: no such run");
    // The command says the same.
    let queued = jobs.queue(&t.db, Idle).await.unwrap();
    t.command("jobs-cancel", [queued.to_string()])
        .await
        .unwrap();
    assert_eq!(
        jobs.state_of(&t.db, queued).await.unwrap().as_deref(),
        Some("cancelled")
    );
    let usage = t.command("jobs-cancel", ["nine"]).await.unwrap_err();
    assert_eq!(usage, "usage: jobs-cancel <id>");
}

/// A worker on `db`, polling every 50 ms, a grace of 200 ms for a run
/// cancelled: stopped by the sender.
fn worker(
    db: &Db,
) -> (
    Jobs,
    tokio::sync::oneshot::Sender<()>,
    tokio::task::JoinHandle<()>,
) {
    let app = sample::bare_app().with(
        jobs()
            .poll(Duration::from_millis(50))
            .cancel_grace(Duration::from_millis(200)),
    );
    let state = app.state(db.clone());
    let jobs = state.services.get::<Jobs>().unwrap().clone();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let handle = {
        let (jobs, db, services) = (jobs.clone(), db.clone(), state.services.clone());
        tokio::spawn(async move {
            let stop_when = async move {
                let _ = stopped.await;
            };
            jobs.work_until(db, services, 4, Vec::new(), stop_when)
                .await
                .unwrap();
        })
    };
    (jobs, stop, handle)
}

/// Waits (5 s at most) for the run `id` to be in `state`.
async fn reaches(jobs: &Jobs, db: &Db, id: i64, state: &str) {
    for _ in 0..250 {
        if jobs.state_of(db, id).await.unwrap().as_deref() == Some(state) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let now = jobs.state_of(db, id).await.unwrap();
    panic!("run {id} is {now:?}, not {state}");
}

/// The run's error and notes, and how long it ran, in ms.
async fn ended(db: &Db, id: i64) -> (Option<String>, Option<String>, f64) {
    let rows: Vec<(Option<String>, Option<String>, f64)> = db
        .query_sql(
            "SELECT error, notes, EXTRACT(EPOCH FROM finished - started)::float8 * 1000 \
             FROM zeste_job_run WHERE id = $1",
            &[zeste::query::Value::Int(id)],
        )
        .await
        .unwrap();
    rows.into_iter().next().unwrap()
}

/// A running run, asked to stop: the job sees it and ends, or is dropped
/// after the grace; `cancelled` either way, never retried, its `Ok` not
/// counted as done, its error noted. A Never run runs to its end.
#[zeste::test(schema, seed = "../seed.sql")]
async fn a_running_run_is_asked_to_stop(t: Test) {
    let db = t.db.clone();
    let (jobs, stop, handle) = worker(&db);
    let heeds = jobs.queue(&db, Heeds { fails: false }).await.unwrap();
    let fails = jobs.queue(&db, Heeds { fails: true }).await.unwrap();
    let deaf = jobs.queue(&db, Deaf).await.unwrap();
    let patient = jobs.queue(&db, Patient).await.unwrap();
    for id in [heeds, fails, deaf, patient] {
        reaches(&jobs, &db, id, "running").await;
        assert_eq!(jobs.cancel(&db, id).await.unwrap(), Cancel::Asked);
    }
    for id in [heeds, fails, deaf, patient] {
        reaches(&jobs, &db, id, "cancelled").await;
    }
    let (error, notes, _) = ended(&db, heeds).await;
    assert_eq!(error.as_deref(), Some("cancelled"));
    assert_eq!(notes.as_deref(), Some("asked: true"));
    let (_, notes, _) = ended(&db, fails).await;
    assert_eq!(
        notes.as_deref(),
        Some("asked: true\ncancelled; it ended with an error: interrupted half-way")
    );
    let (_, notes, ms) = ended(&db, deaf).await;
    assert_eq!(
        notes.as_deref(),
        Some("cancelled; it did not end within the grace, and was dropped")
    );
    assert!(
        ms < 3000.0,
        "dropped after the grace, not its time: {ms} ms"
    );
    let (_, notes, ms) = ended(&db, patient).await;
    assert_eq!(notes.as_deref(), Some("ended"));
    assert!(ms >= 550.0, "a Never run runs to its end: {ms} ms");
    stop.send(()).unwrap();
    handle.await.unwrap();
}

/// A run asked to stop whose worker died (its lease over): cancelled at
/// the next take, not taken again.
#[zeste::test(schema, seed = "../seed.sql")]
async fn a_lost_run_asked_to_stop_is_cancelled(t: Test) {
    let db = t.db.clone();
    let app = sample::bare_app().with(jobs());
    let state = app.state(db.clone());
    let jobs = state.services.get::<Jobs>().unwrap().clone();
    let id = jobs.queue(&db, Idle).await.unwrap();
    db.execute_sql(
        "UPDATE zeste_job_run SET state = 'running', attempt = 1, worker = 'gone', \
         lease_until = now() - interval '1 second' WHERE id = $1",
        &[zeste::query::Value::Int(id)],
    )
    .await
    .unwrap();
    assert_eq!(jobs.cancel(&db, id).await.unwrap(), Cancel::Asked);
    assert!(
        jobs.run_pending(&db, &state.services)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        jobs.state_of(&db, id).await.unwrap().as_deref(),
        Some("cancelled")
    );
}

/// A run's time from its arguments, stored with it: one page (50 ms) is
/// out of time, a hundred (5 s) are not; `jobs-runs` runs.
#[zeste::test(seed = "../seed.sql", app = app())]
async fn a_run_has_its_own_time(t: Test) {
    let jobs = t.jobs().jobs().clone();
    let short = jobs.queue(&t.db, Pages { pages: 1 }).await.unwrap();
    let ran = t.jobs().run_all().await;
    assert_eq!(
        ran[0].1,
        zeste::jobs::Outcome::Failed("longer than its timeout, 50ms".to_owned())
    );
    let long = jobs.queue(&t.db, Pages { pages: 100 }).await.unwrap();
    let ran = t.jobs().run_all().await;
    assert_eq!(ran[0].1, zeste::jobs::Outcome::Done);
    let stored: Vec<(Option<f64>,)> =
        t.db.query_sql(
            "SELECT timeout_secs FROM zeste_job_run WHERE id IN ($1, $2) ORDER BY id",
            &[
                zeste::query::Value::Int(short),
                zeste::query::Value::Int(long),
            ],
        )
        .await
        .unwrap();
    assert_eq!(stored, [(Some(0.05),), (Some(5.0),)]);
    t.command("jobs-runs", Vec::<String>::new()).await.unwrap();
}
