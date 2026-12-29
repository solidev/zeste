//! Jobs on the railway: queued in a request's transaction, scheduled,
//! retried, exclusive, taken again after a lease, out of time.

use zeste::testing::Test;

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use zeste::jobs::{Job, JobCtx, JobError, Jobs, Outcome};
use zeste::mail::{Mailer, Memory};

/// Fails until its third attempt.
#[derive(Serialize, Deserialize)]
struct Flaky;

impl Job for Flaky {
    const NAME: &'static str = "test.flaky";
    const RETRIES: u32 = 1;
    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        Err(JobError::new(format!("attempt {}", ctx.attempt)))
    }
}

/// Fails in a way another attempt would only repeat.
#[derive(Serialize, Deserialize)]
struct Broken;

impl Job for Broken {
    const NAME: &'static str = "test.broken";
    const RETRIES: u32 = 3;
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Err(JobError::fatal("refused for good"))
    }
}

/// Notes how long its lease is, in seconds.
#[derive(Serialize, Deserialize)]
struct Leased;

impl Job for Leased {
    const NAME: &'static str = "test.leased";
    const TIMEOUT: Duration = Duration::from_secs(10);
    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let rows: Vec<(f64,)> = ctx
            .db
            .query_sql(
                "SELECT EXTRACT(EPOCH FROM lease_until - now())::float8 FROM zeste_job_run WHERE id = $1",
                &[zeste::query::Value::Int(ctx.run)],
            )
            .await?;
        ctx.note(format!("{}", rows[0].0.round()));
        Ok(())
    }
}

/// Out of time, and tried again once.
#[derive(Serialize, Deserialize)]
struct Late;

impl Job for Late {
    const NAME: &'static str = "test.late";
    const TIMEOUT: Duration = Duration::from_millis(100);
    const RETRIES: u32 = 1;
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_secs(1)).await;
        Ok(())
    }
}

/// Must never be stopped half-way, nor run twice.
#[derive(Serialize, Deserialize)]
struct Careful {
    ms: u64,
}

impl Job for Careful {
    const NAME: &'static str = "test.careful";
    const INTERRUPT: zeste::jobs::Interrupt = zeste::jobs::Interrupt::Never;
    const TIMEOUT: Duration = Duration::from_secs(5);
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_millis(self.ms)).await;
        Ok(())
    }
}

/// Takes its time, one at a time.
#[derive(Serialize, Deserialize)]
struct Slow {
    ms: u64,
}

impl Job for Slow {
    const NAME: &'static str = "test.slow";
    const EXCLUSIVE: bool = true;
    const TIMEOUT: Duration = Duration::from_millis(500);
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        tokio::time::sleep(Duration::from_millis(self.ms)).await;
        Ok(())
    }
}

fn jobs() -> Jobs {
    sample::jobs::jobs()
        .job::<Flaky>()
        .job::<Broken>()
        .job::<Leased>()
        .job::<Late>()
        .job::<Careful>()
        .job::<Slow>()
}

async fn count(db: &zeste::prelude::Db, sql: &str) -> i64 {
    let rows: Vec<(i64,)> = db.query_sql(sql, &[]).await.unwrap();
    rows[0].0
}

/// The application of these tests: a mailer, the jobs.
fn mailing_app() -> zeste::Application {
    sample::bare_app()
        .with(
            Mailer::new(Memory::new())
                .from("The railway <noreply@railway.example>")
                .templates_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/mail"))
                .unwrap(),
        )
        .with(jobs())
}

/// A queued mail's attachment is stored in `zeste_job_run` as base64, not
/// as a JSON array of numbers (four to five bytes of JSON per byte), and
/// sent as it was given.
#[zeste::test(seed = "../seed.sql", app = mailing_app())]
async fn a_queued_attachment_is_base64(t: Test) {
    let message = zeste::mail::Message::new()
        .to("ana@railway.example")
        .subject("Your ticket")
        .text("Attached.")
        .attach("ticket.pdf", "application/pdf", b"%PDF-1.7\xff".to_vec());
    let jobs = t.jobs().jobs().clone();
    jobs.queue(&t.db, zeste::mail::SendMail(message))
        .await
        .unwrap();
    let args: Vec<(serde_json::Value,)> =
        t.db.query_sql(
            "SELECT args FROM zeste_job_run WHERE job = 'zeste.mail'",
            &[],
        )
        .await
        .unwrap();
    let stored = &args[0].0["attachments"][0]["bytes"];
    assert_eq!(stored, &json!("JVBERi0xLjf/"), "{}", args[0].0);
    t.jobs().run_all().await;
    let sent = &t.mail()[0];
    assert_eq!(sent.attachments[0].bytes, b"%PDF-1.7\xff");
}

// ANCHOR: jobs
#[zeste::test(seed = "../seed.sql", app = mailing_app())]
async fn queued_with_the_write(t: Test) {
    let db = t.db.clone();

    // A reservation: its mail is queued, not sent.
    t.client()
        .token("bob-token")
        .post("/reservations")
        .json(&json!({ "journey": 1, "wagon": 1, "passenger": "00000000-0000-7000-8000-000000000103", "seat": 3 }))
        .await
        .assert_status(201);
    assert!(t.mail().is_empty());
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM zeste_job_run WHERE job = 'zeste.mail' AND state = 'queued'"
        )
        .await,
        1
    );
    // A worker sends it.
    let ran = t.jobs().run_all().await;
    assert_eq!(ran, [("zeste.mail".to_owned(), Outcome::Done)]);
    assert_eq!(t.mail()[0].to, ["bob@railway.example"]);
    // ANCHOR_END: jobs
    // Sent: its body is no longer kept, only what the mail log has.
    let args: Vec<(serde_json::Value,)> = db
        .query_sql(
            "SELECT args FROM zeste_job_run WHERE job = 'zeste.mail'",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(args[0].0["to"], json!(["bob@railway.example"]));
    assert!(args[0].0["subject"].is_string());
    assert!(args[0].0.get("text").is_none(), "{}", args[0].0);

    let jobs = t.jobs().jobs().clone();
    // Queued in a transaction rolled back: not there.
    let tx = db.begin().await.unwrap();
    jobs.queue(tx.db(), Slow { ms: 1 }).await.unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM zeste_job_run WHERE job = 'test.slow'"
        )
        .await,
        0
    );
    // A job the application does not have is refused.
    #[derive(Serialize, Deserialize)]
    struct Unknown;
    impl Job for Unknown {
        const NAME: &'static str = "test.unknown";
        async fn run(self, _: &JobCtx) -> Result<(), JobError> {
            Ok(())
        }
    }
    assert!(jobs.queue(&db, Unknown).await.is_err());
}

#[zeste::test(schema, seed = "../seed.sql")]
async fn scheduled_retried_exclusive(t: Test) {
    let db = t.db.clone();
    let app = sample::bare_app().with(jobs());
    let state = app.state(db.clone());
    let jobs = state.services.get::<Jobs>().unwrap().clone();
    let services = state.services.clone();

    // The schedule: a run of the minute's job was two minutes ago; the
    // latest time since is queued, once.
    db.execute_sql(
        "INSERT INTO zeste_job_run (job, args, run_at, scheduled_for, state, finished) \
         VALUES ('timetable.mark_arrived', 'null', now(), date_trunc('minute', now()) - interval '2 minutes', 'done', now())",
        &[],
    )
    .await
    .unwrap();
    db.execute_sql(
        "UPDATE timetable_journey SET departs_at = now() - interval '3 hours', arrives_at = now() - interval '1 hour' WHERE id = 1",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(jobs.schedule(&db).await.unwrap(), 1);
    assert_eq!(jobs.schedule(&db).await.unwrap(), 0, "queued once");
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert_eq!(ran, [("timetable.mark_arrived".to_owned(), Outcome::Done)]);
    let rows: Vec<(String,)> = db
        .query_sql("SELECT status FROM timetable_journey WHERE id = 1", &[])
        .await
        .unwrap();
    assert_eq!(rows[0].0, "arrived");
    let notes: Vec<(Option<String>,)> = db
        .query_sql("SELECT notes FROM zeste_job_run WHERE job = 'timetable.mark_arrived' ORDER BY id DESC LIMIT 1", &[])
        .await
        .unwrap();
    assert_eq!(notes[0].0.as_deref(), Some("1 journeys arrived"));

    // Retried after a failure, up to its retries.
    let id = jobs.queue(&db, Flaky).await.unwrap();
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert_eq!(
        ran,
        [(
            "test.flaky".to_owned(),
            Outcome::Again("attempt 1".to_owned())
        )]
    );
    assert_eq!(
        jobs.state_of(&db, id).await.unwrap().as_deref(),
        Some("queued")
    );
    // Not due before its delay; then its last attempt.
    assert!(jobs.run_pending(&db, &services).await.unwrap().is_empty());
    db.execute_sql(
        "UPDATE zeste_job_run SET run_at = now() WHERE id = $1",
        &[zeste::query::Value::Int(id)],
    )
    .await
    .unwrap();
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert_eq!(
        ran,
        [(
            "test.flaky".to_owned(),
            Outcome::Failed("attempt 2".to_owned())
        )]
    );
    assert_eq!(
        jobs.state_of(&db, id).await.unwrap().as_deref(),
        Some("failed")
    );
    // A fatal error is not retried, whatever its retries.
    let id = jobs.queue(&db, Broken).await.unwrap();
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert_eq!(
        ran,
        [(
            "test.broken".to_owned(),
            Outcome::Failed("refused for good".to_owned())
        )]
    );
    assert_eq!(
        jobs.state_of(&db, id).await.unwrap().as_deref(),
        Some("failed")
    );

    // Exclusive: two queued, two workers at once: one runs, the other
    // is not taken while it runs, then runs; no attempt lost, never both
    // at once.
    let first = jobs.queue(&db, Slow { ms: 300 }).await.unwrap();
    let second = jobs.queue(&db, Slow { ms: 300 }).await.unwrap();
    let (a, b) = tokio::join!(
        jobs.run_pending(&db, &services),
        jobs.run_pending(&db, &services)
    );
    let mut outcomes: Vec<Outcome> = a
        .unwrap()
        .into_iter()
        .chain(b.unwrap())
        .map(|(_, o)| o)
        .collect();
    outcomes.sort_by_key(|o| format!("{o:?}"));
    assert_eq!(outcomes, [Outcome::Done, Outcome::Done]);
    let overlaps = count(
        &db,
        &format!(
            "SELECT count(*) FROM zeste_job_run a, zeste_job_run b WHERE a.id = {first} AND b.id = {second} \
             AND a.started < b.finished AND b.started < a.finished"
        ),
    )
    .await;
    assert_eq!(overlaps, 0);
    let attempts = count(
        &db,
        &format!("SELECT sum(attempt)::bigint FROM zeste_job_run WHERE id IN ({first}, {second})"),
    )
    .await;
    assert_eq!(attempts, 2);

    // Longer than its timeout: failed.
    let id = jobs.queue(&db, Slow { ms: 2000 }).await.unwrap();
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert!(
        matches!(&ran[0].1, Outcome::Failed(e) if e.contains("timeout")),
        "{ran:?}"
    );
    assert_eq!(
        jobs.state_of(&db, id).await.unwrap().as_deref(),
        Some("failed")
    );
    // Out of time, with a retry left: queued again.
    jobs.queue(&db, Late).await.unwrap();
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert!(
        matches!(&ran[0].1, Outcome::Again(e) if e.contains("timeout")),
        "{ran:?}"
    );

    // A run's lease is the plugin's, 60 s, renewed while it runs.
    let id = jobs.queue(&db, Leased).await.unwrap();
    jobs.run_pending(&db, &services).await.unwrap();
    let notes: Vec<(Option<String>,)> = db
        .query_sql(
            "SELECT notes FROM zeste_job_run WHERE id = $1",
            &[zeste::query::Value::Int(id)],
        )
        .await
        .unwrap();
    assert_eq!(notes[0].0.as_deref(), Some("60"));

    // A Never run whose worker died: failed, not taken again.
    let id = jobs.queue(&db, Careful { ms: 1 }).await.unwrap();
    db.execute_sql(
        "UPDATE zeste_job_run SET state = 'running', attempt = 1, worker = 'gone', lease_until = now() - interval '1 second' WHERE id = $1",
        &[zeste::query::Value::Int(id)],
    )
    .await
    .unwrap();
    assert!(jobs.run_pending(&db, &services).await.unwrap().is_empty());
    assert_eq!(
        jobs.state_of(&db, id).await.unwrap().as_deref(),
        Some("failed")
    );

    // A run whose worker died: taken again once its lease is over.
    let id = jobs.queue(&db, Slow { ms: 1 }).await.unwrap();
    db.execute_sql(
        "UPDATE zeste_job_run SET state = 'running', attempt = 1, worker = 'gone', lease_until = now() - interval '1 second' WHERE id = $1",
        &[zeste::query::Value::Int(id)],
    )
    .await
    .unwrap();
    let ran = jobs.run_pending(&db, &services).await.unwrap();
    assert_eq!(ran, [("test.slow".to_owned(), Outcome::Done)]);
    let attempts: Vec<(i32,)> = db
        .query_sql(
            "SELECT attempt FROM zeste_job_run WHERE id = $1",
            &[zeste::query::Value::Int(id)],
        )
        .await
        .unwrap();
    assert_eq!(attempts[0].0, 2);
}

/// A worker, as `jobs-work` runs one: it takes what is queued, and when it
/// stops, a run that may be interrupted is, and queued again.
#[zeste::test(schema, seed = "../seed.sql")]
async fn a_worker(t: Test) {
    let db = t.db.clone();
    let app = sample::bare_app().with(
        jobs()
            .poll(Duration::from_millis(50))
            .grace(Duration::from_millis(100)),
    );
    let state = app.state(db.clone());
    let jobs = state.services.get::<Jobs>().unwrap().clone();
    let quick = jobs.queue(&db, Slow { ms: 10 }).await.unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let worker = {
        let (jobs, db, services) = (jobs.clone(), db.clone(), state.services.clone());
        tokio::spawn(async move {
            jobs.work_until(db, services, 2, Vec::new(), async move {
                let _ = stopped.await;
            })
            .await
        })
    };
    for _ in 0..100 {
        if jobs.state_of(&db, quick).await.unwrap().as_deref() == Some("done") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        jobs.state_of(&db, quick).await.unwrap().as_deref(),
        Some("done")
    );
    // A long one, running when the worker stops: queued again. A Never
    // one is waited for, past the grace (100 ms).
    let long = jobs.queue(&db, Slow { ms: 400 }).await.unwrap();
    let careful = jobs.queue(&db, Careful { ms: 400 }).await.unwrap();
    for _ in 0..100 {
        let both = [long, careful];
        let mut running = 0;
        for id in both {
            if jobs.state_of(&db, id).await.unwrap().as_deref() == Some("running") {
                running += 1;
            }
        }
        if running == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    stop.send(()).unwrap();
    worker.await.unwrap().unwrap();
    assert_eq!(
        jobs.state_of(&db, long).await.unwrap().as_deref(),
        Some("queued")
    );
    assert_eq!(
        jobs.state_of(&db, careful).await.unwrap().as_deref(),
        Some("done")
    );
}
