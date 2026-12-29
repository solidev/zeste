//! A child process tied to a run: [`JobCtx::command`] starts it in a
//! process group of its own, so that what it starts in turn (AMC, its
//! Perl, its LaTeX) is stopped with it. [`JobChild::wait`] waits for its
//! exit or the run's cancel: on a cancel, `SIGTERM` to the group, then
//! `SIGKILL` after the grace. Dropped (the run out of time, its worker
//! stopping, a panic, the job done with it), it kills the whole group.
//!
//! Unix only for the group; elsewhere the direct child alone is killed
//! (`kill_on_drop`). A child started under another Unix user cannot be
//! signalled without `CAP_KILL`: the error is logged, not hidden. A
//! worker killed by `SIGKILL` leaves its children to the system (a
//! systemd unit's `KillMode=control-group` reaps them).

use std::process::ExitStatus;
use std::time::Duration;

use tokio::process::{ChildStderr, ChildStdin, ChildStdout, Command};
use tokio_util::sync::CancellationToken;

use super::{JobCtx, JobError};

/// A child process of a run ([`JobCtx::command`]): its pipes, its exit,
/// its group killed when it is dropped.
#[derive(Debug)]
pub struct JobChild {
    child: tokio::process::Child,
    /// Its process group's id, its own pid: what is signalled.
    group: Option<u32>,
    /// The run's cancel.
    cancel: CancellationToken,
    /// The time between `SIGTERM` and `SIGKILL`.
    grace: Duration,
}

impl JobCtx {
    /// Starts `command` as a child of the run, in a process group of its
    /// own: [`JobChild::wait`] stops it on the run's cancel, and dropping
    /// it kills the group, what the command started included. Its pipes
    /// are the command's: ask for them (`Stdio::piped()`) before.
    pub fn command(&self, command: Command) -> Result<JobChild, JobError> {
        JobChild::spawn(command, self.cancel.clone(), self.cancel_grace)
    }
}

impl JobChild {
    /// `command` started in a group of its own, tied to `cancel`.
    pub(super) fn spawn(
        mut command: Command,
        cancel: CancellationToken,
        grace: Duration,
    ) -> Result<JobChild, JobError> {
        command.kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        let child = command.spawn().map_err(|e| {
            let program = command.as_std().get_program().to_string_lossy();
            JobError::new(format!("{program}: {e}"))
        })?;
        let group = child.id();
        Ok(JobChild {
            child,
            group,
            cancel,
            grace,
        })
    }

    /// Its process id (and its group's), while it runs.
    pub fn id(&self) -> Option<u32> {
        self.child.id()
    }

    /// Its standard input, when piped; once.
    pub fn stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    /// Its standard output, when piped; once: to read its progress.
    pub fn stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    /// Its standard error, when piped; once.
    pub fn stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    /// Waits for its exit, or for the run's cancel: then its group gets
    /// `SIGTERM`, and `SIGKILL` after the grace, and the run
    /// [`JobError::cancelled`].
    pub async fn wait(&mut self) -> Result<ExitStatus, JobError> {
        tokio::select! {
            status = self.child.wait() => Ok(status?),
            () = self.cancel.cancelled() => {
                self.stop().await;
                Err(JobError::cancelled())
            }
        }
    }

    /// `SIGTERM` to its group, `SIGKILL` after the grace if it is still
    /// there; what is left of the group once it exited, killed.
    async fn stop(&mut self) {
        self.signal(false);
        if tokio::time::timeout(self.grace, self.child.wait())
            .await
            .is_err()
        {
            self.signal(true);
            let _ = self.child.wait().await;
        }
        self.signal(true);
    }

    /// Its group signalled: `SIGKILL` when `kill`, else `SIGTERM`. A group
    /// gone is not an error; another is logged.
    #[cfg(unix)]
    fn signal(&mut self, kill: bool) {
        use rustix::process::{Pid, Signal, kill_process_group};
        // Never 0 nor 1: `kill(-1)` would signal every process it may.
        let Some(pid) = self
            .group
            .and_then(|g| i32::try_from(g).ok())
            .filter(|g| *g > 1)
            .and_then(Pid::from_raw)
        else {
            return;
        };
        let signal = if kill { Signal::KILL } else { Signal::TERM };
        match kill_process_group(pid, signal) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => {}
            Err(error) => {
                tracing::warn!(target: "zeste::job", %error, group = pid.as_raw_pid(), "signalling a run's child processes failed")
            }
        }
    }

    /// The child killed (no group off Unix).
    #[cfg(not(unix))]
    fn signal(&mut self, _kill: bool) {
        let _ = self.child.start_kill();
    }
}

impl Drop for JobChild {
    /// Its whole group killed: the run is over with it.
    fn drop(&mut self) {
        self.signal(true);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, BufReader};

    /// A shell that starts a grandchild, both sleeping: its pid and the
    /// grandchild's.
    async fn started(cancel: &CancellationToken) -> (JobChild, [u32; 2]) {
        let mut command = Command::new("sh");
        command
            .args(["-c", "sleep 60 & echo $!; sleep 60"])
            .stdout(std::process::Stdio::piped());
        let mut child =
            JobChild::spawn(command, cancel.clone(), Duration::from_millis(200)).unwrap();
        let mut lines = BufReader::new(child.stdout().unwrap()).lines();
        let grandchild = lines.next_line().await.unwrap().unwrap().parse().unwrap();
        let id = child.id().unwrap();
        (child, [id, grandchild])
    }

    /// Is `pid` alive (a zombie is not)?
    fn alive(pid: u32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
            stat.rsplit(')')
                .next()
                .is_some_and(|rest| !rest.trim_start().starts_with('Z'))
        })
    }

    async fn gone(pids: [u32; 2]) -> bool {
        for _ in 0..100 {
            if !pids.iter().any(|p| alive(*p)) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }

    #[tokio::test]
    async fn a_child_and_its_own_are_stopped() {
        // Dropped: the group killed.
        let cancel = CancellationToken::new();
        let (child, pids) = started(&cancel).await;
        assert!(pids.iter().all(|p| alive(*p)));
        drop(child);
        assert!(gone(pids).await, "{pids:?} survived the drop");
        // Cancelled while waited for: the group stopped, the run cancelled.
        let (mut child, pids) = started(&cancel).await;
        cancel.cancel();
        assert_eq!(child.wait().await.unwrap_err(), JobError::cancelled());
        assert!(gone(pids).await, "{pids:?} survived the cancel");
    }
}
