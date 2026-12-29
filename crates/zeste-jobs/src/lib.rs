//! Jobs (feature `jobs`): work done outside requests, scheduled or
//! queued, on PostgreSQL.
//!
//! ```ignore
//! # // from: examples/services/src/jobs.rs#jobs
//! /// The plugin: each job the application runs, and when.
//! pub fn jobs() -> Result<Jobs, String> {
//!     Jobs::new()
//!         .job::<IndexScans>()
//!         .job::<SendMail>()
//!         .every("*/10 * * * *", FillVectors::default())?
//!         .every("7 7,13,20 * * *", ForgetImports { days: 30 })?
//!         .timezone("Europe/Paris")
//! }
//! ```
//!
//! A job is a value (its arguments, as JSON) that runs:
//!
//! ```ignore
//! # // from: examples/services/src/projects/index.rs#job
//! /// Writes the index of a project's scans: a line per file, its name and
//! /// its size.
//! #[derive(Debug, Serialize, Deserialize)]
//! pub struct IndexScans {
//!     pub project: ProjectId,
//! }
//!
//! impl Job for IndexScans {
//!     const NAME: &'static str = "projects.index_scans";
//!     const EXCLUSIVE: bool = true;
//!
//!     async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
//!         let query = Query::<Project>::new().filter(Project::id().eq(self.project));
//!         let Some(project) = ctx.db.first(&query).await? else {
//!             return Ok(()); // deleted since
//!         };
//!         let lines = index(ctx, project).await?;
//!         ctx.note(format!("{lines} scans indexed"));
//!         Ok(())
//!     }
//! }
//! ```
//!
//! `jobs.queue(&ctx.db, job)` writes a run through `ctx.db`: inside the
//! request's transaction, so it exists only if the write commits.
//!
//! The table `zeste_job_run` is the queue and the run log: a worker
//! (`jobs-work`) takes the next due run with `FOR UPDATE SKIP LOCKED`,
//! holds it under a lease, runs it within its timeout, and writes how it
//! went. A failed run is retried with a growing delay, up to the job's
//! retries. One worker at a time queues the scheduled runs, each once.
//!
//! A run is cancelled by [`Jobs::cancel`] (the command `jobs-cancel`):
//! a queued one at once, a running one asked to stop, which its job sees
//! ([`JobCtx::cancelled`]) and is dropped after a grace if it does not.
//!
//! A job may say what makes two runs one ([`Job::dedupe`]: a run queued
//! while its twin waits is absorbed by it) and which runs share slots
//! ([`Job::limit`]: a key's runs run N at a time at most; `EXCLUSIVE` is
//! a limit of 1 on its name). A run's lease is short, renewed while it
//! runs: a lost worker's runs are taken again within a minute.
//!
//! [`Jobs`] and its builder, [`JobCtx`], and what the children share (the
//! registry of jobs, the schedules, a run taken) are here; the rest by
//! concern: `cancel.rs` (cancelling a run, [`Cancel`]), `bounds.rs` (a
//! run bounded by its time and its cancel), `child.rs` (a child process
//! of a run, [`JobChild`], its group killed with it), `job.rs` (the [`Job`] trait, [`JobError`], [`Interrupt`], what
//! a run's context does), `tables.rs` (`zeste_job_run`, `zeste_job_state`),
//! `queue.rs` (queueing a run), `schedule.rs` (queueing the scheduled
//! runs that are due), `worker.rs` (taking runs until stopped),
//! `execute.rs` (running one, recording its [`Outcome`]), `keys.rs` (what
//! makes two runs one, [`Dedupe`], and the runs that share slots,
//! [`Limit`]), `lease.rs` (a run's lease and its heartbeat), `plugin.rs`
//! (the health check and the `jobs-*` commands), `listing.rs` (what
//! `jobs-list` and `jobs-runs` print).

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

mod bounds;
mod cancel;
mod child;
mod execute;
mod job;
mod keys;
mod lease;
mod listing;
mod plugin;
mod queue;
mod refresh;
mod schedule;
mod tables;
#[cfg(feature = "testing")]
mod testing;
#[cfg(test)]
mod tests;
mod worker;

pub use cancel::Cancel;
pub use child::JobChild;
pub use execute::Outcome;
pub use job::{Interrupt, Job, JobError};
pub use keys::{Dedupe, Limit};
pub use refresh::RefreshView;
pub use tables::{
    RunRow, RunRowColumn, RunRowPath, StateRow, StateRowColumn, StateRowPath, migrations, prune,
};
#[cfg(feature = "testing")]
pub use testing::{JobsTest, TestJobs};

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::tz::{TimeZone, TimeZoneDatabase};
use serde_json::{Value, json};

use zeste::api::{BoxFuture, Services};
use zeste::db::Db;

/// What a run is given.
pub struct JobCtx {
    /// The database, outside any transaction: what the run writes is
    /// committed as it goes.
    pub db: Db,
    /// The application's services, as a request's `Ctx` has them.
    pub services: Services,
    /// The run's id in `zeste_job_run`.
    pub run: i64,
    /// Its attempt: 1 the first time, 2 the first retry…
    pub attempt: i32,
    /// The job's name, for its state in `zeste_job_state`.
    job: &'static str,
    /// The lines of [`JobCtx::note`], written into the run's `notes`.
    notes: Mutex<Vec<String>>,
    /// Fired when the run is asked to stop ([`JobCtx::cancelled`]).
    cancel: tokio_util::sync::CancellationToken,
    /// [`Jobs::cancel_grace`]: the time a child process is given between
    /// its `SIGTERM` and its `SIGKILL`.
    cancel_grace: Duration,
}

/// A job's [`Job::run`], reading its arguments from JSON.
type RunFn =
    Arc<dyn Fn(Value, Arc<JobCtx>) -> BoxFuture<'static, Result<(), JobError>> + Send + Sync>;

/// A job as the workers know it: how to run it, and its constants.
#[derive(Clone)]
struct Registered {
    run: RunFn,
    /// The arguments of a job given none on the command line: `null` for a
    /// unit struct, `{}` for a struct whose fields all have defaults;
    /// `None` when it needs some.
    no_args: fn() -> Option<Value>,
    /// What is kept of its arguments once a run is over, for a sensitive
    /// job.
    redacted: Option<fn(&Value) -> Value>,
    /// The keys of a run of it, from its arguments.
    keys: fn(&Value) -> keys::Keys,
    /// Its `TIMEOUT`: the time of a run queued without one.
    timeout: Duration,
    retries: u32,
    interrupt: Interrupt,
    /// The job's type: two jobs of one name are one job only if one type.
    type_id: std::any::TypeId,
}

/// Registers `registered` as the job `name`, once: the same job given
/// twice (by two domains, say) is one, two types of one name are a
/// mistake.
#[allow(
    clippy::panic,
    reason = "a mistake of the application's start, said in words at the first run of anything"
)]
fn register(inner: &mut Inner, name: &'static str, registered: Registered) {
    if let Some(known) = inner.jobs.get(name) {
        if known.type_id != registered.type_id {
            panic!(
                "two jobs are named `{name}`: Job::NAME is the job's name in the queue, one job's only"
            );
        }
        return;
    }
    inner.jobs.insert(name, registered);
}

/// A job on a schedule ([`Jobs::every`]).
#[derive(Clone)]
struct Schedule {
    job: &'static str,
    cron: croner::Cron,
    /// The cron expression as written, for the logs and `jobs-list`.
    pattern: String,
    args: Value,
}

/// The jobs plugin, and the service that queues: see the [module](self).
#[derive(Clone)]
pub struct Jobs {
    inner: Arc<Inner>,
}

/// What the builder sets, shared by the clones a worker's tasks hold.
struct Inner {
    jobs: HashMap<&'static str, Registered>,
    schedules: Vec<Schedule>,
    timezone: TimeZone,
    catch_up: bool,
    poll: Duration,
    grace: Duration,
    cancel_grace: Duration,
    lease: Duration,
    /// The settings of the whole plugin given to this one (`timezone`,
    /// `catch_up`, `poll`, `grace`, `cancel_grace`, `lease`): a domain's part that
    /// [`Jobs::include`] adds may not have any.
    settings: Vec<&'static str>,
    /// The time of the first [`Jobs::schedule`]: a schedule that never
    /// queued a run counts from it.
    since: std::sync::OnceLock<jiff::Timestamp>,
}

/// A run taken by a worker.
struct Taken {
    id: i64,
    job: String,
    args: Value,
    attempt: i32,
    /// Its time, as it was queued ([`Job::timeout`]); the job's
    /// `TIMEOUT` when it has none.
    timeout: Option<Duration>,
}

impl Default for Jobs {
    fn default() -> Self {
        Jobs::new()
    }
}

impl Jobs {
    /// No job yet; schedules in UTC, caught up; a poll of 1 s, a grace of
    /// 60 s for a worker that stops, 10 s for a run cancelled.
    pub fn new() -> Jobs {
        Jobs {
            inner: Arc::new(Inner {
                jobs: HashMap::new(),
                schedules: Vec::new(),
                timezone: TimeZone::UTC,
                catch_up: true,
                poll: Duration::from_secs(1),
                grace: Duration::from_secs(60),
                cancel_grace: cancel::CANCEL_GRACE,
                lease: lease::LEASE,
                settings: Vec::new(),
                since: std::sync::OnceLock::new(),
            }),
        }
    }

    #[allow(
        clippy::expect_used,
        reason = "a mistake of the application's start, said in words at the first run of anything"
    )]
    /// A builder method's change, on the one `Inner` no clone shares yet.
    fn change(mut self, f: impl FnOnce(&mut Inner)) -> Jobs {
        f(Arc::get_mut(&mut self.inner).expect("Jobs was cloned or installed before this setting: call the builder methods first, then clone it or give it to the application"));
        self
    }

    /// A job the workers run.
    pub fn job<J: Job>(self) -> Jobs {
        let registered = Registered {
            run: Arc::new(|args, ctx| {
                Box::pin(async move {
                    let job: J = serde_json::from_value(args)
                        .map_err(|e| JobError::fatal(format!("arguments of {}: {e}", J::NAME)))?;
                    job.run(&ctx).await
                })
            }),
            no_args: || {
                [Value::Null, json!({})]
                    .into_iter()
                    .find(|value| serde_json::from_value::<J>(value.clone()).is_ok())
            },
            redacted: J::SENSITIVE.then_some(J::redacted as fn(&Value) -> Value),
            keys: keys::keys_of::<J>,
            timeout: J::TIMEOUT,
            retries: J::RETRIES,
            interrupt: J::INTERRUPT,
            type_id: std::any::TypeId::of::<J>(),
        };
        self.change(|inner| register(inner, J::NAME, registered))
    }

    /// The jobs and schedules of `part`, a domain's (its `ops` crate's
    /// `jobs()`), added to these: each domain declares its own, and the
    /// application includes them, as it gives its models and its
    /// resources. The settings of the whole plugin (`timezone`, `catch_up`,
    /// `poll`, `grace`) are the application's: `part` has none.
    ///
    /// # Panics
    ///
    /// When `part` has a setting of the whole plugin, or a job of the name
    /// of another job of another type: a mistake of the application's
    /// start, said in words.
    #[allow(
        clippy::panic,
        reason = "a mistake of the application's start, said in words at the first run of anything"
    )]
    pub fn include(self, part: Jobs) -> Jobs {
        if let Some(setting) = part.inner.settings.first() {
            panic!(
                "Jobs::include: a domain's jobs set `{setting}`, a setting of the whole plugin: set it on the application's Jobs, the one that includes the others"
            );
        }
        self.change(|inner| {
            for (name, registered) in &part.inner.jobs {
                register(inner, name, registered.clone());
            }
            inner.schedules.extend(part.inner.schedules.iter().cloned());
        })
    }

    /// The job `job` on a schedule: a cron expression of five fields
    /// (`7 5,11,18 * * *`), in [`Jobs::timezone`].
    pub fn every<J: Job>(self, pattern: &str, job: J) -> Result<Jobs, String> {
        let cron: croner::Cron = pattern.parse().map_err(|e| format!("{pattern}: {e}"))?;
        let args = serde_json::to_value(&job).map_err(|e| e.to_string())?;
        let jobs = self.job::<J>();
        Ok(jobs.change(|inner| {
            inner.schedules.push(Schedule {
                job: J::NAME,
                cron,
                pattern: pattern.to_owned(),
                args,
            })
        }))
    }

    /// The materialized view of `M` refreshed on a schedule (a cron
    /// expression, as [`Jobs::every`]), concurrently: [`RefreshView`].
    pub fn refresh<M: zeste::query::Model>(self, pattern: &str) -> Result<Jobs, String> {
        let job = RefreshView {
            view: M::TABLE.to_owned(),
            blocking: false,
        };
        self.every(pattern, job)
    }

    /// The time zone of the schedules (UTC by default): `Europe/Paris`.
    pub fn timezone(self, name: &str) -> Result<Jobs, String> {
        // The machine's time zones, then those in the binary: a machine may
        // have only some of them (Debian's `tzdata` without its old names).
        let tz = TimeZone::get(name)
            .or_else(|_| TimeZoneDatabase::bundled().get(name))
            .map_err(|_| format!("{name}: not a time zone"))?;
        Ok(self.change(|inner| {
            inner.timezone = tz;
            inner.settings.push("timezone");
        }))
    }

    /// A scheduled time missed while no worker ran is queued once, late
    /// (by default), or skipped.
    pub fn catch_up(self, catch_up: bool) -> Jobs {
        self.change(|inner| {
            inner.catch_up = catch_up;
            inner.settings.push("catch_up");
        })
    }

    /// How often an idle worker looks for a run (1 s).
    pub fn poll(self, every: Duration) -> Jobs {
        self.change(|inner| {
            inner.poll = every;
            inner.settings.push("poll");
        })
    }

    /// How long a stopping worker waits for the runs that should not be
    /// interrupted (60 s).
    pub fn grace(self, grace: Duration) -> Jobs {
        self.change(|inner| {
            inner.grace = grace;
            inner.settings.push("grace");
        })
    }
}
