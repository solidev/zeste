//! The plugin: [`Jobs`](super::Jobs) installs its tables, its health check
//! (the runs due and the oldest's age), the commands `jobs-work`,
//! `jobs-run`, `jobs-queue`, `jobs-cancel`, `jobs-list`, `jobs-runs`,
//! `jobs-prune`, and
//! itself as the service that queues.

use jiff::Timestamp;

use super::keys::Keys;
use super::listing::{jobs_list, jobs_runs, print_notes};
use super::queue::{NewRun, Queued, queue_value};
use super::{Cancel, Jobs, Outcome, Taken, migrations, prune};
use zeste::api::{CommandError, CommandInput, Plugin, Setup};
use zeste::db::Db;
use zeste::prelude::SqlValue as Sql;

/// The value after `name` in a command's arguments: `--days 30`.
pub(super) fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

impl Plugin for Jobs {
    fn install(self, setup: &mut Setup<'_>) {
        setup.models(migrations());
        setup.health("jobs", |state| async move { due_runs(&state.db).await });
        self.commands(setup);
        setup.service(self);
    }
}

/// The health check: how many runs are due, how many of them wait for a
/// slot of their limit's key, and how long the oldest has waited.
async fn due_runs(db: &Db) -> Result<Option<String>, String> {
    let rows: Vec<(i64, i64, Option<f64>)> = db
        .query_sql(
            "SELECT count(*), count(*) FILTER (WHERE r.limit_key IS NOT NULL AND (SELECT count(*) FROM zeste_job_run x \
                WHERE x.state = 'running' AND x.limit_key = r.limit_key AND x.lease_until >= statement_timestamp()) >= r.limit_max), \
             EXTRACT(EPOCH FROM statement_timestamp() - min(run_at))::float8 FROM zeste_job_run r \
             WHERE state = 'queued' AND run_at <= statement_timestamp()",
            &[],
        )
        .await
        .map_err(|e| e.to_string())?;
    let (count, waiting, age) = rows.first().copied().unwrap_or((0, 0, None));
    Ok(Some(match (age, waiting) {
        (Some(age), 0) => format!("{count} due, the oldest {age:.0} s"),
        (Some(age), _) => {
            format!("{count} due, {waiting} of them waiting for a slot, the oldest {age:.0} s")
        }
        (None, _) => "none due".to_owned(),
    }))
}

impl Jobs {
    /// The `jobs-*` commands, in the order `help` lists them.
    fn commands(&self, setup: &mut Setup<'_>) {
        let jobs = self.clone();
        setup.command(
            "jobs-work",
            "run jobs until stopped: [--concurrency n] [--only name,name]",
            move |cmd: CommandInput| jobs_work(jobs.clone(), cmd),
        );
        let jobs = self.clone();
        setup.command(
            "jobs-run",
            "run a job now, here: <name> [arguments as JSON]",
            move |cmd: CommandInput| jobs_run(jobs.clone(), cmd),
        );
        let jobs = self.clone();
        setup.command(
            "jobs-queue",
            "queue a run: <name> [arguments as JSON]",
            move |cmd: CommandInput| jobs_queue(jobs.clone(), cmd),
        );
        let jobs = self.clone();
        setup.command(
            "jobs-cancel",
            "cancel a run: queued, at once; running, asked to stop: <id>",
            move |cmd: CommandInput| jobs_cancel(jobs.clone(), cmd),
        );
        let jobs = self.clone();
        setup.command(
            "jobs-list",
            "the jobs, their schedules, their last and usual runs",
            move |cmd: CommandInput| jobs_list(jobs.clone(), cmd),
        );
        let jobs = self.clone();
        setup.command(
            "jobs-runs",
            "the last runs: [--failed] [--name name] [--limit n]",
            move |cmd: CommandInput| jobs_runs(jobs.clone(), cmd),
        );
        setup.command(
            "jobs-prune",
            "delete the finished runs older than --days n (90 by default)",
            jobs_prune,
        );
    }
}

/// `jobs-work`: a worker, until stopped.
async fn jobs_work(jobs: Jobs, cmd: CommandInput) -> Result<(), CommandError> {
    let db = cmd.db()?;
    let concurrency = flag(&cmd.args, "--concurrency")
        .and_then(|n| n.parse().ok())
        .unwrap_or(4);
    let only = flag(&cmd.args, "--only")
        .map(|o| o.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    jobs.work(db, cmd.app.services(), concurrency, only)
        .await
        .map_err(|e| e.to_string().into())
}

/// `jobs-run`: a run of a job, here and now, recorded as any other.
async fn jobs_run(jobs: Jobs, cmd: CommandInput) -> Result<(), CommandError> {
    let db = cmd.db()?;
    let args = &cmd.args;
    let name = args.first().ok_or("usage: jobs-run <name> [json]")?;
    let value = jobs.arguments(name, args.get(1))?;
    // Recorded as a run, not left for a worker: far in the future, never
    // absorbed by a queued twin (it runs here and now); its limit kept, so
    // that the workers count it running.
    let keys = Keys {
        dedupe: None,
        ..jobs.keys(name, &value)
    };
    let timeout = keys.timeout;
    let run = NewRun {
        job: name,
        args: value.clone(),
        at: Timestamp::now() + jiff::SignedDuration::from_hours(24 * 3650),
        priority: 0,
        scheduled: None,
        keys,
    };
    let id = queue_value(&db, run).await.map_err(|e| e.to_string())?.id();
    let taken = Taken {
        id,
        job: name.clone(),
        args: value,
        attempt: 1,
        timeout,
    };
    // Under a lease, as a worker's run: its heartbeat renews it.
    db.execute_sql(
        "UPDATE zeste_job_run SET state = 'running', attempt = 1, started = statement_timestamp(), worker = 'jobs-run', \
         lease_until = statement_timestamp() + make_interval(secs => $2) WHERE id = $1",
        &[Sql::Int(id), Sql::Float(jobs.lease_secs())],
    )
    .await
    .map_err(|e| e.to_string())?;
    // A cancel asked is seen at the lease's beat (every 20 s).
    let cancel = tokio_util::sync::CancellationToken::new();
    let outcome = jobs
        .execute(&db, &cmd.app.services(), &taken, cancel)
        .await
        .map_err(|e| e.to_string())?;
    println!("{name} (run {id}): {outcome:?}");
    let notes: Vec<(Option<String>,)> = db
        .query_sql(
            "SELECT notes FROM zeste_job_run WHERE id = $1",
            &[Sql::Int(id)],
        )
        .await
        .map_err(|e| e.to_string())?;
    print_notes(notes.first().and_then(|n| n.0.as_deref()));
    match outcome {
        Outcome::Done => Ok(()),
        other => Err(format!("{other:?}").into()),
    }
}

/// `jobs-queue`: a run queued now, for a worker.
async fn jobs_queue(jobs: Jobs, cmd: CommandInput) -> Result<(), CommandError> {
    let db = cmd.db()?;
    let args = &cmd.args;
    let name = args.first().ok_or("usage: jobs-queue <name> [json]")?;
    let value = jobs.arguments(name, args.get(1))?;
    let run = NewRun {
        job: name,
        keys: jobs.keys(name, &value),
        args: value,
        at: Timestamp::now(),
        priority: 0,
        scheduled: None,
    };
    match queue_value(&db, run).await.map_err(|e| e.to_string())? {
        Queued::Absorbed(id) => println!("absorbed by run {id}, of the same key, queued already"),
        queued => println!("queued: run {}", queued.id()),
    }
    Ok(())
}

/// `jobs-cancel`: a run cancelled, or asked to stop.
async fn jobs_cancel(jobs: Jobs, cmd: CommandInput) -> Result<(), CommandError> {
    let db = cmd.db()?;
    let usage = "usage: jobs-cancel <id>";
    let id: i64 = cmd.args.first().ok_or(usage)?.parse().map_err(|_| usage)?;
    match jobs.cancel(&db, id).await.map_err(|e| e.to_string())? {
        Cancel::Cancelled => println!("run {id}: cancelled"),
        Cancel::Asked => println!("run {id}: running, asked to stop"),
        Cancel::Over => println!("run {id}: over already, nothing to cancel"),
    }
    Ok(())
}

/// `jobs-prune`: the finished runs older than `--days` deleted.
async fn jobs_prune(cmd: CommandInput) -> Result<(), CommandError> {
    let db = cmd.db()?;
    let days = flag(&cmd.args, "--days")
        .and_then(|n| n.parse().ok())
        .unwrap_or(90);
    let deleted = prune(&db, days).await.map_err(|e| e.to_string())?;
    println!("{deleted} runs deleted");
    Ok(())
}
