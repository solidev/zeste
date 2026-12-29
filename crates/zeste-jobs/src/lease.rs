//! A running run's lease: how long it is held without news of its worker
//! ([`Jobs::lease`], 60 s), renewed by a heartbeat a third of it apart
//! while it runs (`beating`). A worker killed leaves its runs to be taken
//! again (or failed, [`Interrupt::Never`](super::Interrupt::Never)) once
//! their lease is over, and frees their limit's slots then: within a
//! minute, not at the end of their timeout.

use std::future::Future;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use super::Jobs;
use zeste::db::Db;
use zeste::prelude::SqlValue as Sql;

impl Jobs {
    /// How long a running run is held without its worker's heartbeat
    /// (60 s): the heartbeat renews it every third of it. A run whose
    /// worker died is taken again once it is over.
    pub fn lease(self, lease: Duration) -> Jobs {
        self.change(|inner| {
            inner.lease = lease.max(Duration::from_secs(1));
            inner.settings.push("lease");
        })
    }

    /// The lease, in seconds, as `make_interval` reads it.
    pub(super) fn lease_secs(&self) -> f64 {
        self.inner.lease.as_secs_f64()
    }

    /// `run`, its lease renewed every third of it until it is over; a
    /// cancel asked meanwhile fires `cancel` (the worker's poll sees it
    /// sooner, `jobs-run` sees it at a beat).
    pub(super) async fn beating<T>(
        &self,
        db: &Db,
        id: i64,
        cancel: &CancellationToken,
        run: impl Future<Output = T>,
    ) -> T {
        let beat = self.inner.lease / 3;
        let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + beat, beat);
        tokio::pin!(run);
        loop {
            tokio::select! {
                out = &mut run => return out,
                _ = ticks.tick() => self.renew(db, id, cancel).await,
            }
        }
    }

    /// The lease of the run `id` renewed, while it is running; `cancel`
    /// fired when it was asked to stop.
    async fn renew(&self, db: &Db, id: i64, cancel: &CancellationToken) {
        let renewed: Result<Vec<(bool,)>, _> = db
            .query_sql(
                "UPDATE zeste_job_run SET lease_until = statement_timestamp() + make_interval(secs => $2) \
                 WHERE id = $1 AND state = 'running' RETURNING cancel_requested IS NOT NULL",
                &[Sql::Int(id), Sql::Float(self.lease_secs())],
            )
            .await;
        match renewed {
            Ok(rows) if rows.first().is_some_and(|r| r.0) => cancel.cancel(),
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(target: "zeste::job", %error, run = id, "renewing a lease failed")
            }
        }
    }
}

/// The default lease.
pub(super) const LEASE: Duration = Duration::from_secs(60);
