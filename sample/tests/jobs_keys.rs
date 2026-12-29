//! Jobs without duplicates, and with a concurrency limit: a run absorbed
//! by its queued twin (`Job::dedupe`), runs of a key at most N at a time
//! (`Job::limit`), a schedule's run waiting once, a run back in the queue
//! absorbed, a lost worker's run taken again after its short lease.

use zeste::testing::Test;

use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use zeste::jobs::{Dedupe, Job, JobCtx, JobError, Jobs, Limit, Outcome};

/// Absorbed by a twin of the same arguments.
#[derive(Serialize, Deserialize)]
struct Recount {
    line: i64,
    #[serde(default)]
    verbose: bool,
}

impl Job for Recount {
    const NAME: &'static str = "test.recount";
    const RETRIES: u32 = 2;
    fn dedupe(&self) -> Dedupe {
        Dedupe::Args
    }
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Err(JobError::new("again"))
    }
}

/// One queued per job, whatever its arguments.
#[derive(Serialize, Deserialize)]
struct Rebuild {
    why: String,
}

impl Job for Rebuild {
    const NAME: &'static str = "test.rebuild";
    fn dedupe(&self) -> Dedupe {
        Dedupe::Job
    }
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

/// One queued per revision, whatever `force` says.
#[derive(Serialize, Deserialize)]
struct Embed {
    revision: i64,
    force: bool,
}

impl Job for Embed {
    const NAME: &'static str = "test.embed";
    fn dedupe(&self) -> Dedupe {
        Dedupe::Key(format!("revision:{}", self.revision))
    }
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

/// Converts on a shared service: `max` at a time, the key shared with
/// [`Other`].
#[derive(Serialize, Deserialize)]
struct Convert {
    n: i64,
    max: u32,
}

impl Job for Convert {
    const NAME: &'static str = "test.convert";
    fn limit(&self) -> Option<Limit> {
        Some(Limit::new("docling", self.max))
    }
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_millis(150)).await;
        Ok(())
    }
}

/// Another job on the same key.
#[derive(Serialize, Deserialize)]
struct Other;

impl Job for Other {
    const NAME: &'static str = "test.other";
    fn limit(&self) -> Option<Limit> {
        Some(Limit::new("docling", 1))
    }
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_millis(150)).await;
        Ok(())
    }
}

/// Free of any key.
#[derive(Serialize, Deserialize)]
struct Free;

impl Job for Free {
    const NAME: &'static str = "test.free";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

/// Runs longer than three of its leases: kept by its heartbeat.
#[derive(Serialize, Deserialize)]
struct Long;

impl Job for Long {
    const NAME: &'static str = "test.long";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_millis(3500)).await;
        Ok(())
    }
}

/// The scheduled job.
#[derive(Serialize, Deserialize)]
struct Tick;

impl Job for Tick {
    const NAME: &'static str = "test.tick";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

fn jobs() -> Jobs {
    Jobs::new()
        .job::<Recount>()
        .job::<Rebuild>()
        .job::<Embed>()
        .job::<Convert>()
        .job::<Other>()
        .job::<Free>()
        .job::<Long>()
        .every("* * * * *", Tick)
        .unwrap()
}

async fn count(db: &zeste::prelude::Db, sql: &str) -> i64 {
    let rows: Vec<(i64,)> = db.query_sql(sql, &[]).await.unwrap();
    rows[0].0
}

/// The plugin and the services of an application with `jobs`.
fn installed(db: &zeste::prelude::Db, jobs: Jobs) -> (Jobs, zeste::api::Services) {
    let state = sample::bare_app().with(jobs).state(db.clone());
    let jobs = state.services.get::<Jobs>().unwrap().clone();
    (jobs, state.services.clone())
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn dedupe(t: Test) {
    let db = t.db.clone();
    let (jobs, services) = installed(&db, jobs());

    // Args: the same arguments, one run, the same id; others, another.
    let a = jobs
        .queue(
            &db,
            Recount {
                line: 1,
                verbose: false,
            },
        )
        .await
        .unwrap();
    let b = jobs
        .queue(
            &db,
            Recount {
                line: 1,
                verbose: false,
            },
        )
        .await
        .unwrap();
    let c = jobs
        .queue(
            &db,
            Recount {
                line: 2,
                verbose: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
    // Job: one, whatever the arguments.
    let r1 = jobs.queue(&db, Rebuild { why: "a".into() }).await.unwrap();
    let r2 = jobs.queue(&db, Rebuild { why: "b".into() }).await.unwrap();
    assert_eq!(r1, r2);
    // Key: one per revision, whatever `force`.
    let e1 = jobs
        .queue(
            &db,
            Embed {
                revision: 7,
                force: false,
            },
        )
        .await
        .unwrap();
    let e2 = jobs
        .queue(
            &db,
            Embed {
                revision: 7,
                force: true,
            },
        )
        .await
        .unwrap();
    let e3 = jobs
        .queue(
            &db,
            Embed {
                revision: 8,
                force: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(e1, e2);
    assert_ne!(e1, e3);
    assert_eq!(count(&db, "SELECT count(*) FROM zeste_job_run").await, 5);

    // Absorbed by a later twin: moved earlier, its priority raised; by an
    // earlier one: left where it is.
    let soon = Timestamp::now() + jiff::SignedDuration::from_hours(1);
    let late = jobs
        .queue_at(
            &db,
            Embed {
                revision: 9,
                force: false,
            },
            soon + jiff::SignedDuration::from_hours(1),
            0,
        )
        .await
        .unwrap();
    let again = jobs
        .queue_at(
            &db,
            Embed {
                revision: 9,
                force: false,
            },
            soon,
            5,
        )
        .await
        .unwrap();
    assert_eq!(late, again);
    let rows: Vec<(jiff::Timestamp, i32)> = db
        .query_sql(
            "SELECT run_at, priority FROM zeste_job_run WHERE id = $1",
            &[zeste::query::Value::Int(late)],
        )
        .await
        .unwrap();
    assert!((rows[0].0 - soon).as_secs().abs() < 1);
    assert_eq!(rows[0].1, 5);
    jobs.queue_at(
        &db,
        Embed {
            revision: 9,
            force: false,
        },
        soon + jiff::SignedDuration::from_hours(5),
        0,
    )
    .await
    .unwrap();
    let rows: Vec<(jiff::Timestamp,)> = db
        .query_sql(
            "SELECT run_at FROM zeste_job_run WHERE id = $1",
            &[zeste::query::Value::Int(late)],
        )
        .await
        .unwrap();
    assert!((rows[0].0 - soon).as_secs().abs() < 1);

    // A run that fails goes back to the queue; while it runs, its twin is
    // queued: the failed one is absorbed (`skipped`), the twin does the
    // work. Here, by hand: the run taken, a twin queued, then its end.
    db.execute_sql("DELETE FROM zeste_job_run", &[])
        .await
        .unwrap();
    let first = jobs
        .queue(
            &db,
            Recount {
                line: 3,
                verbose: false,
            },
        )
        .await
        .unwrap();
    db.execute_sql(
        "UPDATE zeste_job_run SET state = 'running', attempt = 1, lease_until = now() + interval '1 minute' WHERE id = $1",
        &[zeste::query::Value::Int(first)],
    )
    .await
    .unwrap();
    // Running: it does not absorb a new one.
    let twin = jobs
        .queue(
            &db,
            Recount {
                line: 3,
                verbose: false,
            },
        )
        .await
        .unwrap();
    assert_ne!(first, twin);
    // The twin runs and fails, back in the queue: the first's state
    // stays running; then the first's end, back to the queue, absorbed.
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert_eq!(
        ran,
        [(
            "test.recount".to_owned(),
            Outcome::Again("again".to_owned())
        )]
    );
    db.execute_sql(
        "UPDATE zeste_job_run SET lease_until = now() - interval '1 second' WHERE id = $1",
        &[zeste::query::Value::Int(first)],
    )
    .await
    .unwrap();
    db.execute_sql(
        "UPDATE zeste_job_run SET run_at = now() + interval '1 hour' WHERE id = $1",
        &[zeste::query::Value::Int(twin)],
    )
    .await
    .unwrap();
    // The first, lost by its worker, taken again: fails, goes back,
    // finds its twin queued.
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert_eq!(ran.len(), 1);
    let rows: Vec<(String, Option<String>)> = db
        .query_sql(
            "SELECT state, error FROM zeste_job_run WHERE id = $1",
            &[zeste::query::Value::Int(first)],
        )
        .await
        .unwrap();
    assert_eq!(rows[0].0, "skipped");
    assert!(
        rows[0]
            .1
            .as_deref()
            .unwrap()
            .contains(&format!("absorbed by run {twin}"))
    );
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn limits(t: Test) {
    let db = t.db.clone();
    let (jobs, services) = installed(&db, jobs().poll(Duration::from_millis(20)));

    // Max 1, a key shared by two jobs, three workers' worth of slots: one
    // after the other; a run free of the key passes them.
    for n in 0..3 {
        jobs.queue(&db, Convert { n, max: 1 }).await.unwrap();
    }
    jobs.queue(&db, Other).await.unwrap();
    let free = jobs.queue(&db, Free).await.unwrap();
    work(&jobs, &db, &services, 4, Duration::from_millis(1200)).await;
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM zeste_job_run WHERE state = 'done' AND job <> 'test.tick'"
        )
        .await,
        5
    );
    assert_eq!(overlaps(&db).await, 0, "a limit of 1 ran two at once");
    assert_eq!(
        count(&db, "SELECT max(attempt)::bigint FROM zeste_job_run").await,
        1
    );
    let first_free: Vec<(bool,)> = db
        .query_sql(
            "SELECT (SELECT started FROM zeste_job_run WHERE id = $1) < max(finished) FROM zeste_job_run WHERE limit_key = 'docling'",
            &[zeste::query::Value::Int(free)],
        )
        .await
        .unwrap();
    assert!(first_free[0].0, "the free run waited for the key's");

    // Max 2, two workers taking at once: never more than two.
    db.execute_sql("DELETE FROM zeste_job_run", &[])
        .await
        .unwrap();
    for n in 0..6 {
        jobs.queue(&db, Convert { n, max: 2 }).await.unwrap();
    }
    let (a, b) = tokio::join!(
        work(&jobs, &db, &services, 3, Duration::from_millis(1000)),
        work(&jobs, &db, &services, 3, Duration::from_millis(1000)),
    );
    let _ = (a, b);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM zeste_job_run WHERE state = 'done' AND job <> 'test.tick'"
        )
        .await,
        6
    );
    let most = count(
        &db,
        "SELECT max((SELECT count(*) FROM zeste_job_run b WHERE b.limit_key = 'docling' \
         AND b.started <= a.started AND b.finished > a.started))::bigint \
         FROM zeste_job_run a WHERE a.limit_key = 'docling'",
    )
    .await;
    assert!(most <= 2, "{most} at once");
    assert_eq!(most, 2, "two at once, as allowed");
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn schedules_and_leases(t: Test) {
    let db = t.db.clone();
    let (jobs, services) = installed(&db, jobs().lease(Duration::from_secs(1)));

    // The schedule's run still waits when its next time comes: that time
    // is absorbed, written `skipped`, and not queued again.
    db.execute_sql(
        "INSERT INTO zeste_job_run (job, args, run_at, scheduled_for, dedupe_key) \
         VALUES ('test.tick', 'null', now() + interval '1 hour', date_trunc('minute', now()) - interval '2 minutes', \
         'test.tick:schedule:' || md5('null'))",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(jobs.schedule(&db).await.unwrap(), 0);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM zeste_job_run WHERE job = 'test.tick' AND state = 'skipped'"
        )
        .await,
        1
    );
    assert_eq!(jobs.schedule(&db).await.unwrap(), 0, "absorbed once");
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM zeste_job_run WHERE job = 'test.tick'"
        )
        .await,
        2
    );

    // A run longer than three leases (1 s here) keeps its lease: not
    // taken by another worker meanwhile.
    db.execute_sql("DELETE FROM zeste_job_run", &[])
        .await
        .unwrap();
    let long = jobs.queue(&db, Long).await.unwrap();
    let (ran, other) = tokio::join!(jobs.run_pending(&db, &services), async {
        tokio::time::sleep(Duration::from_millis(2500)).await;
        jobs.run_pending(&db, &services).await
    });
    assert_eq!(ran.unwrap(), [("test.long".to_owned(), Outcome::Done)]);
    assert!(
        other.unwrap().is_empty(),
        "taken while its lease was renewed"
    );
    assert_eq!(
        count(
            &db,
            &format!("SELECT attempt::bigint FROM zeste_job_run WHERE id = {long}")
        )
        .await,
        1
    );
}

/// A worker of `concurrency` slots, for `long`.
async fn work(
    jobs: &Jobs,
    db: &zeste::prelude::Db,
    services: &zeste::api::Services,
    concurrency: usize,
    long: Duration,
) {
    jobs.work_until(
        db.clone(),
        services.clone(),
        concurrency,
        Vec::new(),
        tokio::time::sleep(long),
    )
    .await
    .unwrap();
}

/// The pairs of runs of the key `docling` that ran at once.
async fn overlaps(db: &zeste::prelude::Db) -> i64 {
    count(
        db,
        "SELECT count(*) FROM zeste_job_run a, zeste_job_run b WHERE a.id < b.id \
         AND a.limit_key = 'docling' AND b.limit_key = 'docling' \
         AND a.started < b.finished AND b.started < a.finished",
    )
    .await
}
