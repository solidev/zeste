//! [`RefreshView`]: a materialized view refreshed by a job, on a schedule
//! ([`Jobs::refresh`](super::Jobs::refresh)) or when the application queues
//! it (after an import).

use serde::{Deserialize, Serialize};

use super::{Job, JobCtx, JobError};

/// Refreshes the materialized view `view` (concurrently: its readers are
/// not blocked; `blocking` for a view without a unique index).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshView {
    /// The view's name: its model's table.
    pub view: String,
    /// `REFRESH MATERIALIZED VIEW` without `CONCURRENTLY`.
    #[serde(default)]
    pub blocking: bool,
}

impl Job for RefreshView {
    const NAME: &'static str = "zeste.refresh_view";

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        ctx.db
            .refresh_view(&self.view, self.blocking)
            .await
            .map_err(|e| JobError::new(format!("refreshing {}: {e}", self.view)))
    }
}
