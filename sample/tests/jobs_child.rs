//! A run's child process (`JobCtx::command`): a shell and the process it
//! starts, both stopped when the run is cancelled, and when it is out of
//! time. Linux: a process is looked for in `/proc`.
#![cfg(target_os = "linux")]

use zeste::testing::Test;

use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use zeste::jobs::{Cancel, Job, JobCtx, JobError, Jobs};
use zeste::prelude::Db;

/// A shell that starts a grandchild, both sleeping a minute; notes its
/// pid and the grandchild's, then waits for it.
#[derive(Serialize, Deserialize)]
struct Shell {
    timeout_ms: u64,
}

impl Job for Shell {
    const NAME: &'static str = "test.shell";
    fn timeout(&self) -> Duration {
        Duration::from_millis(self.timeout_ms)
    }
    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let mut command = tokio::process::Command::new("sh");
        command
            .args(["-c", "sleep 60 & echo $!; sleep 60"])
            .stdout(Stdio::piped());
        let mut child = ctx.command(command)?;
        let stdout = child.stdout().ok_or_else(|| JobError::fatal("no stdout"))?;
        let grandchild = BufReader::new(stdout).lines().next_line().await?;
        let pid = child.id().ok_or_else(|| JobError::fatal("no pid"))?;
        ctx.note(format!("{pid} {}", grandchild.unwrap_or_default()));
        child.wait().await?;
        Ok(())
    }
}

/// Is `pid` alive (a zombie is not)?
fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        stat.rsplit(')')
            .next()
            .is_some_and(|rest| !rest.trim_start().starts_with('Z'))
    })
}

/// The pids the run `id` noted, once it noted them (5 s at most).
async fn noted(db: &Db, id: i64) -> Vec<u32> {
    for _ in 0..250 {
        let rows: Vec<(Option<String>,)> = db
            .query_sql(
                "SELECT notes FROM zeste_job_run WHERE id = $1",
                &[zeste::query::Value::Int(id)],
            )
            .await
            .unwrap();
        if let Some(notes) = rows[0].0.as_deref() {
            let first = notes.lines().next().unwrap_or_default();
            return first.split(' ').map(|p| p.parse().unwrap()).collect();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("run {id} noted no pid");
}

/// Waits (2 s at most) for every one of `pids` to be gone.
async fn all_gone(pids: &[u32]) -> bool {
    for _ in 0..100 {
        if !pids.iter().any(|p| alive(*p)) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

/// Waits (5 s at most) for the run `id` to be in `state`.
async fn reaches(jobs: &Jobs, db: &Db, id: i64, state: &str) {
    for _ in 0..250 {
        if jobs.state_of(db, id).await.unwrap().as_deref() == Some(state) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("run {id} is not {state}");
}

/// A run's shell and its grandchild: both gone after a cancel, and, in
/// another run, after its timeout (the run's future dropped).
#[zeste::test(schema, seed = "../seed.sql")]
async fn a_child_and_its_own_are_stopped(t: Test) {
    let db = t.db.clone();
    let app = sample::bare_app().with(
        sample::jobs::jobs()
            .job::<Shell>()
            .poll(Duration::from_millis(50))
            .cancel_grace(Duration::from_millis(500)),
    );
    let state = app.state(db.clone());
    let jobs = state.services.get::<Jobs>().unwrap().clone();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let worker = {
        let (jobs, db, services) = (jobs.clone(), db.clone(), state.services.clone());
        tokio::spawn(async move {
            let stop_when = async move {
                let _ = stopped.await;
            };
            jobs.work_until(db, services, 2, Vec::new(), stop_when)
                .await
        })
    };
    // Cancelled: noted, then the cancel; its pids are read once it ends.
    let cancelled = jobs.queue(&db, Shell { timeout_ms: 30_000 }).await.unwrap();
    reaches(&jobs, &db, cancelled, "running").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(jobs.cancel(&db, cancelled).await.unwrap(), Cancel::Asked);
    reaches(&jobs, &db, cancelled, "cancelled").await;
    let pids = noted(&db, cancelled).await;
    assert_eq!(pids.len(), 2, "{pids:?}");
    assert!(all_gone(&pids).await, "{pids:?} survived the cancel");
    // Out of time: dropped, its group killed.
    let late = jobs.queue(&db, Shell { timeout_ms: 500 }).await.unwrap();
    reaches(&jobs, &db, late, "failed").await;
    let pids = noted(&db, late).await;
    assert_eq!(pids.len(), 2, "{pids:?}");
    assert!(all_gone(&pids).await, "{pids:?} survived the timeout");
    stop.send(()).unwrap();
    worker.await.unwrap().unwrap();
}
