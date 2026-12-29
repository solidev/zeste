//! A run's bounds: its time and its cancel. `bounded` runs a job's
//! future until it returns, its time is over (dropped), or it is asked to
//! stop ([`Jobs::cancel`](super::Jobs::cancel)): then it is given the
//! grace to end by itself, and dropped after it, unless it may never be
//! interrupted ([`Interrupt::Never`](super::Interrupt::Never)), which
//! only its time bounds. `judged` says what the end comes to, an
//! [`Outcome`].

use std::future::Future;
use std::time::Duration;

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::{JobError, Outcome};

/// How a run's future ended.
#[derive(Debug)]
pub(super) enum Ended {
    /// It returned, not asked to stop.
    Returned(Result<(), JobError>),
    /// Its time was over: dropped.
    TimedOut,
    /// Asked to stop: what it returned within the grace, `None` when it
    /// was dropped.
    Cancelled(Option<Result<(), JobError>>),
}

/// What bounds a run.
pub(super) struct Bounds {
    /// Its time.
    pub timeout: Duration,
    /// Fired when it is asked to stop.
    pub cancel: CancellationToken,
    /// How long it is given once asked.
    pub grace: Duration,
    /// [`Interrupt::Never`](super::Interrupt::Never): never dropped for a
    /// cancel, only past its time.
    pub never: bool,
}

/// `run` within its bounds: see the [module](self).
pub(super) async fn bounded<F>(run: F, bounds: Bounds) -> Ended
where
    F: Future<Output = Result<(), JobError>>,
{
    let deadline = after(bounds.timeout);
    tokio::pin!(run);
    let first = tokio::time::timeout_at(deadline, async {
        tokio::select! {
            out = &mut run => Some(out),
            () = bounds.cancel.cancelled() => None,
        }
    })
    .await;
    match first {
        Err(_) => return Ended::TimedOut,
        // Woken by the cancel, it may have ended before the cancel's
        // branch was chosen: what it returned is a cancelled run's still.
        Ok(Some(out)) if bounds.cancel.is_cancelled() => return Ended::Cancelled(Some(out)),
        Ok(Some(out)) => return Ended::Returned(out),
        Ok(None) => {}
    }
    let end = match bounds.never {
        true => deadline,
        false => deadline.min(after(bounds.grace)),
    };
    Ended::Cancelled(tokio::time::timeout_at(end, &mut run).await.ok())
}

/// The instant `duration` from now; thirty years for a duration too long
/// to add.
fn after(duration: Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(duration)
        .unwrap_or_else(|| now + Duration::from_secs(30 * 365 * 24 * 3600))
}

/// What a run's end comes to, and a line for its notes: a failure is
/// tried again while `retries` allow (`attempt` counts from 1), unless it
/// says another attempt would only repeat it; a cancelled run is never
/// tried again, whatever it returned.
pub(super) fn judged(
    ended: Ended,
    attempt: i32,
    retries: u32,
    timeout: Duration,
) -> (Outcome, Option<String>) {
    let retry_left = (attempt as u32) <= retries;
    match ended {
        Ended::Returned(Ok(())) => (Outcome::Done, None),
        Ended::Returned(Err(e)) if e.retry && retry_left => (Outcome::Again(e.message), None),
        Ended::Returned(Err(e)) => (Outcome::Failed(e.message), None),
        // Out of time: tried again as a failure is, while RETRIES allow.
        Ended::TimedOut => {
            let why = format!("longer than its timeout, {timeout:?}");
            match retry_left {
                true => (Outcome::Again(why), None),
                false => (Outcome::Failed(why), None),
            }
        }
        Ended::Cancelled(Some(Ok(()))) => (Outcome::Cancelled, None),
        // JobChild::wait's, after the cancel: nothing more to note.
        Ended::Cancelled(Some(Err(e))) if e == JobError::cancelled() => (Outcome::Cancelled, None),
        Ended::Cancelled(Some(Err(e))) => (
            Outcome::Cancelled,
            Some(format!("cancelled; it ended with an error: {e}")),
        ),
        Ended::Cancelled(None) => (
            Outcome::Cancelled,
            Some("cancelled; it did not end within the grace, and was dropped".to_owned()),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(cancel: &CancellationToken, never: bool) -> Bounds {
        Bounds {
            timeout: Duration::from_millis(400),
            cancel: cancel.clone(),
            grace: Duration::from_millis(50),
            never,
        }
    }

    /// A job that sleeps `ms`, or stops when asked if `heeds`.
    async fn sleeping(ms: u64, heeds: Option<CancellationToken>) -> Result<(), JobError> {
        let sleep = tokio::time::sleep(Duration::from_millis(ms));
        match heeds {
            Some(cancel) => tokio::select! {
                () = sleep => Ok(()),
                () = cancel.cancelled() => Err(JobError::new("stopped")),
            },
            None => {
                sleep.await;
                Ok(())
            }
        }
    }

    /// `run` bounded, its cancel fired after 20 ms when `cancel`.
    async fn ended(
        run: impl Future<Output = Result<(), JobError>>,
        token: &CancellationToken,
        cancel: bool,
        never: bool,
    ) -> Ended {
        if cancel {
            let token = token.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                token.cancel();
            });
        }
        bounded(run, bounds(token, never)).await
    }

    #[tokio::test]
    async fn a_run_ends_by_itself_by_its_time_or_by_a_cancel() {
        let token = CancellationToken::new();
        assert!(matches!(
            ended(sleeping(1, None), &token, false, false).await,
            Ended::Returned(Ok(()))
        ));
        assert!(matches!(
            ended(sleeping(1000, None), &token, false, false).await,
            Ended::TimedOut
        ));
        // Asked: it heeds and returns, within the grace.
        let heeds = Some(token.clone());
        let out = ended(sleeping(1000, heeds), &token, true, false).await;
        assert!(matches!(out, Ended::Cancelled(Some(Err(_)))), "{out:?}");
        // Asked: it does not heed, dropped after the grace, before its time.
        let token = CancellationToken::new();
        let started = Instant::now();
        let out = ended(sleeping(1000, None), &token, true, false).await;
        assert!(matches!(out, Ended::Cancelled(None)), "{out:?}");
        assert!(started.elapsed() < Duration::from_millis(300));
        // Never: waited for, though asked.
        let token = CancellationToken::new();
        let out = ended(sleeping(150, None), &token, true, true).await;
        assert!(matches!(out, Ended::Cancelled(Some(Ok(())))), "{out:?}");
    }

    #[test]
    fn a_cancelled_run_is_never_tried_again() {
        let error = || Some(Err(JobError::new("broken")));
        let timeout = Duration::from_secs(1);
        let (outcome, note) = judged(Ended::Cancelled(error()), 1, 3, timeout);
        assert_eq!(outcome, Outcome::Cancelled);
        assert_eq!(
            note.as_deref(),
            Some("cancelled; it ended with an error: broken")
        );
        let (outcome, _) = judged(Ended::TimedOut, 1, 3, timeout);
        assert_eq!(
            outcome,
            Outcome::Again("longer than its timeout, 1s".to_owned())
        );
    }
}
