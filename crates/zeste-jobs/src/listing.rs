//! What the commands `jobs-list` and `jobs-runs` print: a line per job
//! (its schedules, its keys, its runs done), a line per run (its state,
//! what it waits for, its error, its notes).

use super::Jobs;
use super::plugin::flag;
use zeste::api::{CommandError, CommandInput};
use zeste::prelude::SqlValue as Sql;

/// A job's runs done: how many, the median and longest seconds, the last.
type Stats = (i64, Option<f64>, Option<f64>, Option<String>);

/// A run, as `jobs-runs` prints it: its notes last, its time before.
type RunLine = (
    i64,
    String,
    String,
    i32,
    Option<String>,
    Option<String>,
    Option<f64>,
    Option<String>,
);

/// A run's notes ([`JobCtx::note`](super::JobCtx::note)), a line each,
/// indented under the run's line.
pub(super) fn print_notes(notes: Option<&str>) {
    for line in notes.unwrap_or_default().lines() {
        println!("    {line}");
    }
}

/// `jobs-list`: a line per job, by name.
pub(super) async fn jobs_list(jobs: Jobs, cmd: CommandInput) -> Result<(), CommandError> {
    let db = cmd.db()?;
    let mut names: Vec<&str> = jobs.inner.jobs.keys().copied().collect();
    names.sort_unstable();
    for name in names {
        let stats: Vec<Stats> = db
            .query_sql(
                "SELECT count(*), \
                 percentile_cont(0.5) WITHIN GROUP (ORDER BY EXTRACT(EPOCH FROM finished - started))::float8, \
                 max(EXTRACT(EPOCH FROM finished - started))::float8, \
                 CAST(max(finished) AS text) FROM zeste_job_run WHERE job = $1 AND state = 'done'",
                &[Sql::Text(name.to_owned())],
            )
            .await
            .map_err(|e| e.to_string())?;
        let stats = stats.into_iter().next().unwrap_or((0, None, None, None));
        println!("{}", jobs.list_line(name, stats));
    }
    Ok(())
}

impl Jobs {
    /// A job's line of `jobs-list`: its schedules, its runs done, how long
    /// they took, the last.
    fn list_line(&self, name: &str, (runs, p50, max, last): Stats) -> String {
        let schedules: Vec<&str> = self
            .inner
            .schedules
            .iter()
            .filter(|s| s.job == name)
            .map(|s| s.pattern.as_str())
            .collect();
        format!(
            "{name}\tschedule: {}\t{}\truns done: {runs}\tmedian: {}\tlongest: {}\tlast: {}",
            if schedules.is_empty() {
                "-".to_owned()
            } else {
                schedules.join(" | ")
            },
            self.keys_line(name),
            p50.map_or("-".to_owned(), |s| format!("{s:.1} s")),
            max.map_or("-".to_owned(), |s| format!("{s:.1} s")),
            last.unwrap_or_else(|| "-".to_owned()),
        )
    }
}

impl Jobs {
    /// A job's keys, as `jobs-list` prints them: `dedupe: args  limit:
    /// docling/1`; read from a run of no arguments, `per run` for a job
    /// that needs some (its keys may come from them).
    fn keys_line(&self, name: &str) -> String {
        let Some(job) = self.inner.jobs.get(name) else {
            return String::new();
        };
        let Some(args) = (job.no_args)() else {
            return "dedupe: per run\tlimit: per run".to_owned();
        };
        let keys = (job.keys)(&args);
        let dedupe = match keys.dedupe {
            None => "-".to_owned(),
            Some((_, Some(_))) => "args".to_owned(),
            Some((key, None)) if key == name => "job".to_owned(),
            Some((key, None)) => key,
        };
        let limit = keys
            .limit
            .map_or("-".to_owned(), |(key, max)| format!("{key}/{max}"));
        format!("dedupe: {dedupe}\tlimit: {limit}")
    }
}

/// `jobs-runs`: the last runs, the latest first.
pub(super) async fn jobs_runs(jobs: Jobs, cmd: CommandInput) -> Result<(), CommandError> {
    let db = cmd.db()?;
    let args = &cmd.args;
    let failed = args.iter().any(|a| a == "--failed");
    let name = flag(args, "--name").map(str::to_owned);
    let limit: i64 = flag(args, "--limit")
        .and_then(|n| n.parse().ok())
        .unwrap_or(30);
    let rows: Vec<RunLine> = db
        .query_sql(
            "SELECT id, job, state, attempt, \
             COALESCE(CAST(started AS text), '') || ' → ' || COALESCE(CAST(finished AS text), ''), \
             concat_ws('; ', waiting.why, error), timeout_secs, notes \
             FROM zeste_job_run r LEFT JOIN LATERAL (SELECT 'waiting for ' || r.limit_key || ' (' || count(*) || ' running)' AS why \
                FROM zeste_job_run x WHERE r.state = 'queued' AND x.state = 'running' AND x.limit_key = r.limit_key \
                AND x.lease_until >= statement_timestamp() HAVING count(*) >= r.limit_max) waiting ON true \
             WHERE ($1 = false OR state = 'failed') AND ($2::text IS NULL OR job = $2) \
             ORDER BY id DESC LIMIT $3",
            &[
                Sql::Bool(failed),
                name.map_or(Sql::Null, Sql::Text),
                Sql::Int(limit),
            ],
        )
        .await
        .map_err(|e| e.to_string())?;
    for (id, job, state, attempt, when, error, timeout, notes) in rows {
        println!(
            "{id}\t{job}\t{state}\tattempt {attempt}\t{}\t{}{}",
            when.unwrap_or_default(),
            error.unwrap_or_default(),
            jobs.own_timeout(&job, timeout),
        );
        print_notes(notes.as_deref());
    }
    Ok(())
}

impl Jobs {
    /// A run's time, as `jobs-runs` prints it after its error: only when
    /// it is not its job's `TIMEOUT` ([`Job::timeout`](super::Job::timeout)
    /// gave another).
    fn own_timeout(&self, job: &str, timeout: Option<f64>) -> String {
        let Some(timeout) = timeout.and_then(|t| std::time::Duration::try_from_secs_f64(t).ok())
        else {
            return String::new();
        };
        match self.inner.jobs.get(job) {
            Some(registered) if registered.timeout == timeout => String::new(),
            _ => format!("\ttimeout {timeout:?}"),
        }
    }
}
