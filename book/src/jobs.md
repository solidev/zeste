# Jobs

Some work does not belong in a request: an import every night, a sync
with another system, statistics, mail in bulk, a long export a user asked
for. The `jobs` plugin runs that work outside requests, either on a
schedule or when a request asks for it. It needs nothing but PostgreSQL:
the queue is a table, and the workers are your application's own binary.

> **Coming from Django:** this is what Celery (with Celery beat for the
> schedules) or django-q do. There is no broker to run: no Redis, no
> RabbitMQ. A job is queued in the same database transaction as the
> request's write, so a job never runs for a write that was rolled back.

## Setting it up

Turn on the Cargo feature `jobs`:

```toml
# Cargo.toml of the application
zeste = { version = "…", features = ["jobs"] }
```

Then give the plugin to the application, with its jobs and their
schedules. The railway marks its journeys arrived every minute, and
sends its mail through the queue:

```rust
// sample/src/jobs.rs
pub fn jobs() -> zeste::jobs::Jobs {
    zeste::jobs::Jobs::new()
        // Queued mail (`Mailer::queue`): a reservation's confirmation.
        .job::<zeste::mail::SendMail>()
        .every("* * * * *", MarkArrived)
        .expect("a schedule")
        .timezone("Europe/Paris")
        .expect("a time zone")
}

// sample/src/lib.rs, in app()
        .with(jobs::jobs())
```

The plugin needs no environment variable. Its tables, `zeste_job_run`
and `zeste_job_state`, come with its migrations.

Then start a worker, a second process beside the server:

```bash
cargo run -p sample -- jobs-work --concurrency 4
```

## Writing a job {#a-job}

A job is a Rust value that implements [`Job`](api:zeste::jobs::Job). The value holds the job's
arguments: it is stored as JSON in the queue, so it derives `Serialize`
and `Deserialize`. Its `run` method does the work.

```rust
// sample/src/jobs.rs
use zeste::jobs::{Interrupt, Job, JobCtx, JobError};
use serde::{Deserialize, Serialize};

/// Journeys whose arrival time has passed are `arrived`: every minute.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkArrived;

impl Job for MarkArrived {
    const NAME: &'static str = "timetable.mark_arrived";
    /// Two at once would only do the same work twice.
    const EXCLUSIVE: bool = true;
    const INTERRUPT: Interrupt = Interrupt::Safe;

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let changed = ctx
            .db
            .execute_sql(
                "UPDATE timetable_journey SET status = 'arrived' \
                 WHERE status IN ('planned', 'running') AND arrives_at < now()",
                &[],
            )
            .await?;
        ctx.db.wrote("timetable_journey");
        // How many runs found nothing to do: a state kept across runs.
        let idle: u64 = ctx.state().await?.unwrap_or(0);
        ctx.set_state(&if changed == 0 { idle + 1 } else { 0 })
            .await?;
        ctx.note(format!("{changed} journeys arrived"));
        Ok(())
    }
}
```

`NAME` is the job's name in the queue, in the log and on the command
line. The other constants are optional; they say how the job runs:

- `EXCLUSIVE` (`false` by default): only one run of the job at a time,
  across every worker. Use it for a job that two runs at once would only
  repeat, or would get wrong. A run queued while another runs waits for
  it ([At most N at a time](#limits)).
- `TIMEOUT` (an hour by default): a run that takes longer is dropped (its
  future is no longer polled) and counted as failed: tried again while
  `RETRIES` allows. A run's time may come from its arguments instead
  ([A run's time](#a-runs-time)). Dropping a run's future does not stop
  a program it started, unless it started it with
  [`ctx.command`](#child-process).
- `RETRIES` (`0` by default): how many times a failed run is tried
  again. The next attempts wait 1 minute, then 5, then 30.
- `INTERRUPT` (`Safe` by default): what a worker that stops does with a
  run in progress. See [Stopping a worker](#stopping-a-worker).
- `SENSITIVE` (`false` by default): the arguments hold secrets. Once a
  run is over (done, or failed for good), they are replaced in
  `zeste_job_run` by what `fn redacted(args: &Value) -> Value` keeps of
  them (nothing by default). The mail job is sensitive and keeps the
  recipients and the subject.

A [`JobError`](api:zeste::jobs::JobError) is a message. Any error type converts into one, so `?`
works on database errors and the like. Such an error is retried, while
`RETRIES` allows. For a failure that another attempt would only repeat,
return `JobError::fatal("…")`: the run is marked failed at once. (A run
whose arguments cannot be read is.) `JobError::new("…")` is the error
that is retried.

### What a job is given {#job-ctx}

[`JobCtx`](api:zeste::jobs::JobCtx) is to a job what [`Ctx`](api:zeste::api::Ctx) is to a request:

| Field or method | What it is |
| --- | --- |
| `ctx.db` | the database, outside any transaction |
| `ctx.service::<T>()` | a service of the application, as a request has it |
| `ctx.note(line)` | a line of the run's log, kept with the run |
| `ctx.state::<T>()`, `ctx.set_state(&value)` | a value kept from one run of the job to the next |
| `ctx.run` | the run's id in `zeste_job_run` |
| `ctx.attempt` | its attempt: 1, then 2 for the first retry… |
| `ctx.cancelled()`, `ctx.is_cancelled()` | the run is asked to stop ([Cancelling a run](#cancel)) |
| `ctx.command(command)` | a program run by the job, stopped with it ([A child process](#child-process)) |
| `ctx.publish(topic, &value)` | an [event](events.md) to the requests that listen to `topic` (feature `events`): a run's progress, pushed to the page that started it |

#### The database

`ctx.db` is not in a transaction: what a run writes is committed as it
goes, and stays written if the run fails later. For work that must be
all or nothing, open one:

```rust
let tx = ctx.db.begin().await?;
billing_ops::freeze_invoices(tx.db(), self.month).await?;
billing_ops::close_month(tx.db(), self.month).await?;
tx.commit().await?; // both, or neither
```

A transaction holds its locks until it ends. A job that goes through a
million rows is better as batches of a thousand, each its own
transaction, than as one.

SQL written by hand changes tables zeste does not know about: tell it
with `ctx.db.wrote("timetable_journey")`, as a request would, so that
what observes the table (a cache, say) hears of it.

#### The services

`ctx.service::<T>()` finds a service by its type: those the plugins give
(the `Mailer`, the `Cache`, the `Storage`), and those the application
gives with `.service(value)`. It is an `Option`: `None` when the
application has no such service, which another attempt would not
change, so the job fails for good:

```rust
use zeste::mail::{MailError, Mailer, Message};

/// Reminds a customer of an invoice not paid.
#[derive(Debug, Serialize, Deserialize)]
pub struct SendReminder {
    pub invoice: i64,
}

impl Job for SendReminder {
    const NAME: &'static str = "billing.send_reminder";
    const RETRIES: u32 = 3;

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let mailer = ctx
            .service::<Mailer>()
            .ok_or_else(|| JobError::fatal("no mailer: the application has no Mailer"))?;
        let invoice = billing_ops::invoice(&ctx.db, self.invoice)
            .await?
            // Deleted since it was queued: no attempt will find it.
            .ok_or_else(|| JobError::fatal(format!("no invoice {}", self.invoice)))?;
        let message = Message::new()
            .to(&invoice.email)
            .subject(&format!("Invoice {} is due", invoice.number))
            .text("…");
        mailer.send(&ctx.db, message).await.map_err(|e| match e {
            // The transport may take it later: tried again.
            MailError::Temporary(_) => JobError::new(e.to_string()),
            // Another attempt would only repeat it.
            MailError::Invalid(_) | MailError::Permanent(_) => JobError::fatal(e.to_string()),
        })?;
        ctx.note(format!("reminder sent to {}", invoice.email));
        Ok(())
    }
}
```

A service of the application's own is given in `app()`, and found the
same way by requests and jobs:

```rust
// src/lib.rs, in app()
        .service(Erp::from_env().expect("ERP_URL"))

// in a job
let erp = ctx.service::<Erp>().ok_or_else(|| JobError::fatal("no ERP client"))?;
```

#### Notes

`ctx.note(line)` adds a line to the run's log: what it did, what it
skipped, how many. The lines are written into the run's `notes` when the
run ends, done or failed, so a failed run tells how far it got:

```rust
ctx.note(format!("{read} rows read"));
ctx.note(format!("{created} created, {updated} updated, {ignored} ignored"));
if !unknown.is_empty() {
    ctx.note(format!("unknown codes: {}", unknown.join(", ")));
}
```

`jobs-run` and `jobs-runs` print them, indented under each run
([The log of the runs](#the-log)):

```text
$ jobs-runs --name billing.import --limit 1
812	billing.import	done	attempt 1	2026-12-06 02:00:00.41+00 → 2026-12-06 02:00:03.97+00
    1204 rows read
    37 created, 1160 updated, 7 ignored
    unknown codes: X12, X40
```

Each attempt writes its own: a retried run keeps the notes of its last
attempt. A run whose worker was killed has none, since they were never
written. For what you want to see while the run goes, or to keep from
every attempt, use the log: `tracing::info!(..)` in a job carries the
job's name, the run and the attempt.

#### State kept across runs

`ctx.state::<T>()` reads a value that a previous run kept with
`ctx.set_state(&value)`: `None` until a run has kept one. It is any
type that serializes, stored as JSON in `zeste_job_state`, one per job.
An import uses it to read only what is new since the last run:

```rust
/// Where the last import stopped.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Cursor {
    last_id: i64,
}

impl Job for Import {
    const NAME: &'static str = "billing.import";
    const EXCLUSIVE: bool = true;

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let mut cursor: Cursor = ctx.state().await?.unwrap_or_default();
        let erp = ctx.service::<Erp>().ok_or_else(|| JobError::fatal("no ERP client"))?;
        let rows = erp.orders_after(cursor.last_id, 1000).await?;
        let tx = ctx.db.begin().await?;
        for row in &rows {
            billing_ops::save_order(tx.db(), row).await?;
        }
        tx.commit().await?;
        // Kept once the batch is committed.
        if let Some(last) = rows.last() {
            cursor.last_id = last.id;
            ctx.set_state(&cursor).await?;
        }
        ctx.note(format!("{} orders imported", rows.len()));
        Ok(())
    }
}
```

What to know about the state:

- **It is the job's, not the run's.** Every run of the job reads the
  same value, whatever its arguments. An import of several sources keeps
  a map, `HashMap<String, Cursor>`, keyed by the source.
- **`set_state` writes at once,** through `ctx.db`, outside the work's
  transaction. Keep it after the work has committed: if the run fails
  between the two, the next run does the last batch again, which a job
  written to be run twice ([Good habits](#good-habits)) allows.
- **Two runs at once would overwrite each other's.** A job that keeps a
  state is `EXCLUSIVE`.
- **To start over,** delete its row: `DELETE FROM zeste_job_state WHERE
  job = 'billing.import'`. A type changed so that the stored value no
  longer reads fails the run (`state` gives an error): give the new
  fields `#[serde(default)]`.

#### The run and its attempt

`ctx.run` is the run's id: the same across its attempts, and when a
stopping worker queues it again. It makes a key for a system that
must not do a thing twice:

```rust
erp.post_payment(&payment, &format!("zeste-run-{}", ctx.run)).await?; // the ERP's idempotency key
```

`ctx.attempt` starts at 1. A job may do less, or otherwise, when it is
tried again:

```rust
if ctx.attempt > 1 {
    ctx.note(format!("attempt {}: without the attachments", ctx.attempt));
}
```

## Twice the same work {#dedupe}

A request that saves a document queues its indexing. Saved five times
in a minute, it would queue five runs that index the same text. A job
says what makes two runs one with [`dedupe`](api:zeste::jobs::Job::dedupe):

```rust
impl Job for IndexRevision {
    const NAME: &'static str = "documents.index_revision";

    fn dedupe(&self) -> Dedupe {
        Dedupe::Args
    }
    // …
}
```

While a run of the same key is *queued*, queueing again writes nothing:
`jobs.queue(..)` gives the id of the run already waiting, which will do
the work. A run already *running* does not count: it may have read the
document before the last save, so the new run is queued.

| [`Dedupe`](api:zeste::jobs::Dedupe) | One run queued per… |
| --- | --- |
| `Off` (the default) | queue: every queue writes a run |
| `Job` | job, whatever its arguments: a cache rebuilt, a nightly recount |
| `Args` | job and arguments, compared as JSON |
| `Key(format!("revision:{}", self.revision))` | job and key, when some arguments do not matter |

The key is computed when the run is queued, and stored with it
(`zeste_job_run.dedupe_key`, prefixed by the job's name: two jobs never
absorb each other). A unique index makes it hold when two requests
queue at once: the second waits for the first to commit, then finds its
run.

A run absorbed by a run queued for later moves it earlier, and raises
its priority: what was asked is never done later than asked.

A run that fails and goes back to the queue while its twin was queued
meanwhile is marked `skipped` ("absorbed by run N"): the twin does the
work.

## At most N at a time {#limits}

The documents' text is extracted by a conversion service that handles
one file at a time; several at once only time out. A job names the key
whose runs share slots with [`limit`](api:zeste::jobs::Job::limit):

```rust
impl Job for ExtractRevision {
    const NAME: &'static str = "documents.extract_revision";

    fn limit(&self) -> Option<Limit> {
        Some(Limit::new("docling", 1))
    }
    // …
}
```

A worker does not take a run whose key already has its `max` runs
running: the run waits in the queue, spends no attempt, and the runs
behind it of other keys pass it. The key is not prefixed by the job's
name, so two jobs naming `docling` share its slots. It may come from
the arguments: `Limit::new(format!("source:{}", self.source), 1)`, one
crawl per source at a time.

`EXCLUSIVE` is the common case: `Limit::new(NAME, 1)`, one run of the
job at a time. A job that writes `limit` itself replaces it.

The workers take their runs one at a time (a lock held for the
statement that takes one, about a millisecond), so two workers never
count the same free slot.

## Refreshing a materialized view {#refresh}

`Jobs::refresh::<M>(pattern)` refreshes the [materialized
view](migrations.md#materialized-views) of `M` on a schedule, concurrently
(its readers not blocked):

```rust
// sample/src/jobs.rs
.refresh::<network_models::RegionStats>("0 * * * *")
```

The job is [`RefreshView`](api:zeste::jobs::RefreshView) (`zeste.refresh_view`),
which the application may also queue (after an import).

## Running a job on a schedule

`.every(pattern, job)` runs `job` on a cron schedule of five fields
(minute, hour, day of the month, month, day of the week). It also
registers the job:

```rust
Jobs::new()
    .every("* * * * *", MarkArrived)?                       // every minute
    .every("7 7,13,20 * * *", Sync { full: false })?        // at 7:07, 13:07, 20:07
    .timezone("Europe/Paris")?
```

The schedules follow the time zone given by `.timezone(..)` (UTC by
default), across daylight saving changes.

Each scheduled time gives exactly one run, even with several workers.
When no worker was running at a scheduled time (during a deployment,
say), the run is queued once, late, when a worker comes back. With
`.catch_up(false)`, such a missed time is skipped instead.

> **Coming from Django:** this replaces Celery beat's
> `CELERY_BEAT_SCHEDULE`. There is no separate beat process: the
> workers take turns to queue the scheduled runs.

## Queuing a job from a request {#queued-by-a-request}

A request can ask for work to be done later. Register the job with
`.job::<J>()`, then queue it:

```rust
// in app()
.with(zeste::jobs::Jobs::new().job::<RenderLayout>())

// in a hook or an action
let jobs = ctx.service::<zeste::jobs::Jobs>().unwrap();
let run = jobs.queue(&ctx.db, RenderLayout { id }).await?;
```

`queue` gives the run's id. A job the plugin does not know (one never
given to `.job::<J>()` or `.every(..)`) is refused with an error.

The run is written through `ctx.db`, so it is part of the request's
transaction. A write that is rolled back takes its job with it, and a
worker never sees a run before the request has committed.

`jobs.state_of(db, run)` says where a run is: `queued`, `running`,
`done`, `failed`, `skipped` or `cancelled`. A front end can poll it to wait for the
work it asked for.

`jobs.queue_at(db, job, when, priority)` queues a run for a later time,
with a priority: a higher priority runs first.

To send mail after the write commits, use `mailer.queue(ctx, message)`:
a worker sends it, and tries again three times if the transport fails
([Mail](mail.md#queued)). It needs `.job::<zeste::mail::SendMail>()` on the plugin.

## Cancelling a run {#cancel}

[`jobs.cancel(db, run)`](api:zeste::jobs::Jobs::cancel) stops a run. It says what it did, a
[`Cancel`](api:zeste::jobs::Cancel):

| `Cancel` | The run was | What happens |
| --- | --- | --- |
| `Cancelled` | queued | `cancelled` at once: no worker takes it |
| `Asked` | running | asked to stop: its worker tells the job within a poll (a second), and the run ends `cancelled` |
| `Over` | done, failed, skipped or cancelled already | nothing |

A run that is not there is an error, `run 42: no such run`. `cancel` is
one `UPDATE` through `db`: in a request's transaction, it holds only if
the request commits. From a terminal, `jobs-cancel 42` does the same and
prints what it did.

A job asked to stop sees it on its context: `ctx.cancelled()` is a
future that is ready then, to `select!` on beside the work;
`ctx.is_cancelled()` is for a loop between its steps. The job stops
cleanly (tells a program to stop, removes its temporary folder, notes
where it was) and returns:

```rust
async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
    for page in pages {
        if ctx.is_cancelled() {
            ctx.note(format!("stopped at page {page}"));
            return Ok(());
        }
        read(page).await?;
    }
    Ok(())
}
```

What the job returns once asked does not change the outcome: the run
is `cancelled`, never tried again, and an error it returns is only noted
(`cancelled; it ended with an error: …`). A job that does not listen is
dropped after a grace, 10 seconds (`.cancel_grace(..)` changes it), as a
timeout drops it, and noted so (`cancelled; it did not end within the
grace, and was dropped`). An `Interrupt::Never` job is told, but never
dropped: it runs to its end, its `TIMEOUT` bounding it, and is
`cancelled` then.

A run asked to stop whose worker is gone (stopped, or killed) is
cancelled by the next worker that looks for a run, not taken again.

There is no route that cancels a run: who may cancel which run is the
application's to say. An action checks it, then calls `cancel`:

```rust
#[action(POST)]
pub async fn stop(ctx: &Ctx, mode: ProjectMode, project: Project) -> Result<Stopped, ApiError> {
    // The project is the requester's: its resource's mode found it.
    let run = project.analysis.ok_or(ApiError::NotFound)?;
    let jobs = ctx.service::<zeste::jobs::Jobs>().unwrap();
    let cancel = jobs.cancel(&ctx.db, run).await;
    let cancel = cancel.map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(Stopped { asked: cancel == zeste::jobs::Cancel::Asked })
}
```

> **Coming from Django:** this is Celery's `revoke(task_id)` for a queued
> task and `revoke(task_id, terminate=True)` for a running one, except
> that the job is asked first and given its grace; it is not killed by a
> signal sent to the worker's process.

## A run's time {#a-runs-time}

`TIMEOUT` is the time of every run of a job. When the time depends on the
arguments (800 pages to read take longer than 8), the job says so with
[`timeout(&self)`](api:zeste::jobs::Job::timeout):

```rust
impl Job for Analyse {
    const NAME: &'static str = "exams.analyse";
    fn timeout(&self) -> Duration {
        Duration::from_secs(60 + 2 * self.pages)
    }
    // …
}
```

It is computed when the run is queued, and stored with it
(`timeout_secs`): a run keeps the time it was queued with, even if a
later version of the job says another. `jobs-runs` shows it after the
run's error when it is not the job's `TIMEOUT`.

## A child process {#child-process}

A job that runs a program (a converter, a scanner, a compiler) runs it
through [`ctx.command(command)`](api:zeste::jobs::JobCtx::command), which takes a `tokio::process::Command`
and gives a [`JobChild`](api:zeste::jobs::JobChild):

```rust
let mut command = tokio::process::Command::new("auto-multiple-choice");
command.args(["analyse", "--projet", &dir]).stdout(Stdio::piped());
let mut child = ctx.command(command)?;
let mut lines = BufReader::new(child.stdout().unwrap()).lines();
while let Some(line) = lines.next_line().await? {
    // `%PROGRESS 0.42`: published to the page that waits
}
child.wait().await?;
```

The program is started in a process group of its own, so that what it
starts in turn (AMC starts Perl, which starts LaTeX) is stopped with it:

- **On a cancel**, `child.wait()` sends `SIGTERM` to the group, then
  `SIGKILL` after the grace, and answers `Err(JobError::cancelled())`:
  `?` ends the run, `cancelled`.
- **When the `JobChild` is dropped**, its whole group gets `SIGKILL`:
  the run out of time, its worker stopping, a panic, or the job done
  with it. A program the command left running in the background is
  killed then too.

`kill_on_drop` alone, tokio's, would kill the program and leave what it
started running. What `ctx.command` cannot do:

- A program started under another Unix user (`CommandExt::uid`) can
  only be signalled by a worker that has `CAP_KILL`, or through a helper
  of that user that relays the signal. The failure is logged (`signalling
  a run's child processes failed`, target `zeste::job`), not hidden.
- A worker killed by `SIGKILL` cannot stop anything: its run is taken
  again after its lease (failed, for `Interrupt::Never`), and its
  programs are the system's to stop. A systemd unit's
  `KillMode=control-group` (its default) stops them with the worker.
- Off Unix, there are no process groups: the program alone is killed.

## Organising the jobs {#organising}

Each domain declares its jobs, and its schedules, in its `ops` crate,
beside the functions they call. The application includes them, as it
gives the models and the resources of each domain
([Organising an application](crates.md)).

A domain's `ops` crate gives its jobs as a `Jobs` of its own, built the
usual way:

```rust
// crates/billing/billing-ops/src/jobs.rs
use zeste::jobs::Jobs;

/// Billing's jobs: an invoice sent once its order is paid, the month
/// closed on its first night.
pub fn jobs() -> Jobs {
    Jobs::new()
        .job::<SendInvoice>()
        .every("0 2 1 * *", CloseMonth)
        .expect("a schedule")
}
```

and the application includes each, with [`.include(..)`](api:zeste::jobs::Jobs::include),
in the one `Jobs` it gives `app()`:

```rust
// src/lib.rs, in app()
        .with(
            zeste::jobs::Jobs::new()
                .timezone("Europe/Paris")
                .expect("a time zone")
                .job::<zeste::mail::SendMail>()
                .include(billing_ops::jobs::jobs())
                .include(timetable_ops::jobs::jobs()),
        )
```

A job queued by a request must be written there, in `ops`: the
domain's api crate names its type to queue it, and an api crate depends
on `ops`, never on the application crate.

A job that is only scheduled, and whose run is one call to its domain,
may stay in the application crate. The sample's `MarkArrived` does that,
in `sample/src/jobs.rs`: it calls `Journey::mark_arrived`, and the
timetable has no `ops` crate.

What is the application's and what is a domain's:

- **The settings of the whole plugin are the application's:**
  `.timezone(..)`, `.catch_up(..)`, `.poll(..)`, `.grace(..)`. A domain's
  schedules are read in the application's time zone. A domain's `Jobs`
  that sets one is refused by `include`, when the application starts: a
  domain would otherwise impose its time zone on the others.
- **One plugin.** `include` adds a domain's jobs to the application's
  `Jobs`; a second `.with(Jobs::new()…)` would not, it would replace the
  first.
- **One name, one job.** Two domains may both register the same job (the
  mail, say): it is one job. Two types of one `NAME` are refused when the
  application starts.

The builder methods are called before the plugin is cloned or given to
the application: called after, they panic, with a message that says so.

> **Coming from Django:** each domain's `jobs()` is its `tasks.py`, with
> its share of `CELERY_BEAT_SCHEDULE` beside it. Nothing is discovered:
> a domain that is not included has no job run, and a request that
> queues one of its jobs gets an error.

## Good habits {#good-habits}

**Name a job `<domain>.<what it does>`:** `billing.send_invoice`,
`timetable.mark_arrived`. The name is written in every run of the queue
and the log, and keys the job's state. Once deployed, it is the job's
identity: renamed, the runs already queued under the old name fail
(`not a job of this worker`), and the state kept by `set_state` is lost.

**Give a job ids, not objects.** Its value is stored as JSON when it is
queued and read when it runs, maybe minutes later. `SendInvoice { id }`
reads the invoice as it is when it runs; a whole invoice in the
arguments would be a copy of what it was.

**Change the arguments as a stored format.** Runs queued by the previous
version are read by the new one. A field added with
`#[serde(default)]` reads them; a field removed or renamed makes them
fail at once (their arguments cannot be read).

**Let a run be done twice.** A run stopped by a worker that stops
(`Interrupt::Safe`), or retried after a failure, runs again from the
start. Write it so that a second run finds the work done: `UPDATE … WHERE
status = 'planned'` rather than "set the next status". When that cannot
be, say so with `Interrupt::Never`, and keep the run short.

**Cut a long job in runs.** A run of an hour holds its lease for an
hour, and a worker that stops either waits for it or starts it over. An
import of a million rows is better as a run that queues one run per
thousand, each `Safe`, or as a scheduled run that does a batch and
keeps where it stopped with `set_state`.

**Make exclusive what must not overlap.** A scheduled job that takes
longer than its period would otherwise run twice at once: with
`EXCLUSIVE`, the next one waits for it. A schedule never has two runs
waiting: a time that comes while its last run still waits is absorbed
by it (a `skipped` row).

**Say the `dedupe` of a job queued by a write.** A write repeated
queues its job each time: `Dedupe::Args` (or a `Key`) keeps one run
waiting.

**Test the plugin as `app()` builds it.** A test that takes the `Jobs`
of the application's services (`state.services.get::<Jobs>()`) checks
that every job a request queues is registered, and that every domain is
included, which nothing checks when the code compiles
([Testing jobs](#testing-jobs)).

## Workers

A worker is your application started with the command `jobs-work`:

```bash
cargo run -p sample -- jobs-work --concurrency 4
```

It runs up to `--concurrency` runs at once (4 by default). Start as many
workers as you like, on as many machines: they share the queue safely.
`--only a,b` limits a worker to the jobs named, so that a heavy job can
have workers of its own.

### How a worker takes a run

A worker takes the next run that is due, with the highest priority
first, then the oldest. It uses `FOR UPDATE SKIP LOCKED`, so two workers
never take the same run, and passes over a run whose [limit](#limits)
is reached. It holds the run under a *lease* of a minute, renewed every
20 seconds while the run goes on, and writes how the run went when it
ends.

A worker that dies (killed, out of memory) leaves its runs `running`.
When their lease ends, within a minute, another worker takes them
again, and their limits' slots are free. `.lease(..)` changes the
minute.

Every 20 seconds, one worker at a time queues the scheduled runs that are
due. Each idle worker looks for work every second (`.poll(..)` changes
that).

### Stopping a worker

On SIGTERM or Ctrl-C, a worker stops taking runs. What it does with the
runs in progress depends on each job's `INTERRUPT`:

- `Interrupt::Safe`: the run is stopped at once and queued again. A
  worker started later runs it from the start.
- `Interrupt::Avoid`: the worker waits for the run to end, within its
  grace period (a minute; `.grace(..)` changes it). A run that is still
  going when the grace ends is stopped and queued again.
- `Interrupt::Never`: the run is never stopped, and never run twice. The
  worker waits for it to end, however long it takes (its `TIMEOUT`
  bounds it). If the worker is killed before (the orchestrator gave up
  waiting), the run's lease ends and the run is marked failed,
  `interrupted: its worker stopped before it ended`, rather than taken
  again by another worker: run it again by hand if it is safe to.

Set your orchestrator's stop timeout (Kubernetes'
`terminationGracePeriodSeconds`) a little longer than the grace, and,
for a worker that runs `Never` jobs, longer than their `TIMEOUT`.

A worker also reads, once per poll while it has runs, which of them are
asked to stop ([Cancelling a run](#cancel)): one query for all of them.

## The log of the runs {#the-log}

The table `zeste_job_run` is both the queue and the log: one row per run,
with its job, its arguments, its state (`queued`, `running`, `done`,
`failed`, `skipped`, `cancelled`), its attempt, the worker that ran it, its times, its
error and its notes.

A run is `skipped` when another run did its work: a scheduled time
that came while its schedule's last run still waited, or a run going
back to the queue that found its twin queued ([Twice the same
work](#dedupe)). Its `error` names the run that absorbed it.

The plugin adds commands to read and drive it:

```bash
cargo run -p sample -- jobs-list                       # each job, its schedules, its usual times
cargo run -p sample -- jobs-runs --failed              # the last failed runs
cargo run -p sample -- jobs-run timetable.mark_arrived        # run it now, here
```

On the sample's data (`book/queries-project/run.sh` runs them):

```text
{{#include ../queries-project/out/cmd-jobs-list.txt}}
```

```text
{{#include ../queries-project/out/cmd-jobs-run.txt}}
```

```text
{{#include ../queries-project/out/cmd-jobs-runs.txt}}
```

`jobs-run` runs a job at once, in the process you started, and prints
how it went, with its notes. It is for a person at a terminal, or for a Kubernetes
CronJob if you prefer those to a worker's schedules. The run is recorded
in the log like the others.

`/ready` tells how many runs are due and the age of the oldest
([Health](health.md)): a number that keeps growing means the workers are
not keeping up, or are not running.

## Testing jobs

In a test, there is no worker. `jobs.run_pending(&db, &services)` runs
every run that is due, here, one after the other, and gives what each
came to. `jobs.schedule(&db)` queues what the schedules say is due.

```rust
// sample/tests/jobs.rs
let jobs = state.services.get::<Jobs>().unwrap().clone();
// … a request that queues a mail …
let ran = jobs.run_pending(&db, &state.services).await.unwrap();
assert_eq!(ran, [("zeste.mail".to_owned(), Outcome::Done)]);
```

What a run came to is an [`Outcome`](api:zeste::jobs::Outcome), the `status` of its row in
`zeste_job_run`:

| `Outcome` | When | Its row |
| --- | --- | --- |
| `Done` | the job answered `Ok` | `done` |
| `Failed(message)` | it answered an error and has no attempt left, or ran past its timeout, or is not a job of this worker | `failed`, with the message |
| `Again(message)` | it answered an error that may be retried and has an attempt left | `queued` again, later; `skipped` when a twin of its dedupe key was queued meanwhile |
| `Skipped(why)` | another run does its work | `skipped` |
| `Cancelled` | it was asked to stop while it ran ([Cancelling a run](#cancel)) | `cancelled` |

## Reference

### The constants of `Job`

| Constant | Default | Meaning |
| --- | --- | --- |
| [`NAME`](api:zeste::jobs::Job::NAME) | (required) | its name in the queue and the log |
| [`EXCLUSIVE`](api:zeste::jobs::Job::EXCLUSIVE) | `false` | one run at a time across every worker: the default of `limit`, `Limit::new(NAME, 1)` |
| [`TIMEOUT`](api:zeste::jobs::Job::TIMEOUT) | an hour | a run past it fails, and is retried as any failure; the default of `timeout(&self)` |
| [`RETRIES`](api:zeste::jobs::Job::RETRIES) | `0` | runs again after a failure, after 1, 5, then 30 minutes |
| [`SENSITIVE`](api:zeste::jobs::Job::SENSITIVE) | `false` | the arguments are replaced by [`redacted(&args)`](api:zeste::jobs::Job::redacted) once a run is over |
| [`INTERRUPT`](api:zeste::jobs::Job::INTERRUPT) | `Safe` | `Safe`: stopped and queued again when a worker stops; `Avoid`: waited for within the grace, then queued again; `Never`: waited for however long, and failed (not run again) if its worker dies |

### The methods of `Job`

| Method | Default | Meaning |
| --- | --- | --- |
| [`run(self, ctx)`](api:zeste::jobs::Job::run) | (required) | the work |
| [`dedupe(&self)`](api:zeste::jobs::Job::dedupe) | `Dedupe::Off` | what makes two queued runs one ([Twice the same work](#dedupe)) |
| [`limit(&self)`](api:zeste::jobs::Job::limit) | `Limit::new(NAME, 1)` when `EXCLUSIVE`, else none | the key whose runs run at most N at a time ([At most N at a time](#limits)) |
| [`timeout(&self)`](api:zeste::jobs::Job::timeout) | `TIMEOUT` | this run's time, from its arguments, stored when it is queued ([A run's time](#a-runs-time)) |
| [`redacted(&args)`](api:zeste::jobs::Job::redacted) | `null` | what is kept of a sensitive job's arguments |

### `Jobs`

| Method | What it does |
| --- | --- |
| [`Jobs::new()`](api:zeste::jobs::Jobs::new) | the plugin, without jobs |
| [`.job::<J>()`](api:zeste::jobs::Jobs::job) | a job the workers run, and that requests may queue |
| [`.job::<zeste::mail::SendMail>()`](api:zeste::mail::SendMail) | the job that sends the mail [`Mailer::queue`](api:zeste::mail::Mailer::queue) queues (the job is the mail crate's) |
| [`.every(pattern, job)`](api:zeste::jobs::Jobs::every) | `job` on a cron schedule of five fields; registers the job |
| [`.include(jobs)`](api:zeste::jobs::Jobs::include) | the jobs and schedules of a domain's `Jobs`, which sets no setting of the whole plugin |
| [`.timezone(name)`](api:zeste::jobs::Jobs::timezone) | the schedules' time zone, UTC by default |
| [`.catch_up(false)`](api:zeste::jobs::Jobs::catch_up) | a scheduled time missed while no worker ran is skipped, not run late |
| [`.poll(duration)`](api:zeste::jobs::Jobs::poll) | how often an idle worker looks for a run (1 s) |
| [`.grace(duration)`](api:zeste::jobs::Jobs::grace) | how long a stopping worker waits for runs it should not interrupt (60 s) |
| [`.lease(duration)`](api:zeste::jobs::Jobs::lease) | how long a running run is held without its worker's heartbeat (60 s) |
| [`.cancel_grace(duration)`](api:zeste::jobs::Jobs::cancel_grace) | how long a run asked to stop is given before it is dropped, and a child process between `SIGTERM` and `SIGKILL` (10 s) |
| [`queue(db, job)`](api:zeste::jobs::Jobs::queue), [`queue_at(db, job, when, priority)`](api:zeste::jobs::Jobs::queue_at) | queues a run; gives the id of the run that will do the work, its queued twin's when absorbed |
| [`state_of(db, run)`](api:zeste::jobs::Jobs::state_of) | the state of a run |
| [`cancel(db, run)`](api:zeste::jobs::Jobs::cancel) | cancels a queued run, asks a running one to stop: a [`Cancel`](api:zeste::jobs::Cancel) |
| [`run_pending(db, services)`](api:zeste::jobs::Jobs::run_pending) | runs what is due, here (for tests) |
| [`schedule(db)`](api:zeste::jobs::Jobs::schedule) | queues the scheduled runs that are due (for tests) |
| [`work(db, services, concurrency, only)`](api:zeste::jobs::Jobs::work), [`work_until(…, stop)`](api:zeste::jobs::Jobs::work_until) | a worker, in your own process |

### Commands

| Command | What it does |
| --- | --- |
| `jobs-work [--concurrency n] [--only a,b]` | a worker, until SIGTERM or Ctrl-C |
| `jobs-run <name> [json]` | runs one now, in this process, and prints how it went, and its notes |
| `jobs-queue <name> [json]` | queues one |
| `jobs-cancel <id>` | cancels a queued run, asks a running one to stop |
| `jobs-list` | each job, its schedules, its dedupe and limit, how many runs are done, their median and longest times, the last |
| `jobs-runs [--failed] [--name n] [--limit n]` | the last runs (30 by default), each with what it waits for (`waiting for docling (1 running)`), its own time when not its job's `TIMEOUT`, and its notes |
| `jobs-prune [--days n]` | deletes the finished runs older than that (90 days by default) |

The `json` of `jobs-run` and `jobs-queue` is the job's arguments. When it
is left out, the job is given none: `null` for a unit struct, such as
`MarkArrived`, or `{}` for a struct whose fields all have defaults. A job
that needs arguments says so.
