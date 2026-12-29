//! The railway's jobs: what runs outside requests.

use serde::{Deserialize, Serialize};
use zeste::jobs::{Interrupt, Job, JobCtx, JobError};

/// Journeys whose arrival time has passed are `arrived`: every minute.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkArrived;

impl Job for MarkArrived {
    const NAME: &'static str = "timetable.mark_arrived";
    /// Two at once would only do the same work twice.
    const EXCLUSIVE: bool = true;
    const INTERRUPT: Interrupt = Interrupt::Safe;

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let changed = timetable_models::Journey::mark_arrived(&ctx.db).await?;
        // How many runs found nothing to do: a state kept across runs.
        let idle: u64 = ctx.state().await?.unwrap_or(0);
        ctx.set_state(&if changed == 0 { idle + 1 } else { 0 })
            .await?;
        ctx.note(format!("{changed} journeys arrived"));
        Ok(())
    }
}

/// The application's jobs: the plugin, its jobs and schedules.
pub fn jobs() -> zeste::jobs::Jobs {
    zeste::jobs::Jobs::new()
        // Queued mail (`Mailer::queue`): a reservation's confirmation.
        .job::<zeste::mail::SendMail>()
        .every("* * * * *", MarkArrived)
        .expect("a schedule")
        // The regions' figures, a materialized view, every hour.
        .refresh::<network_models::RegionStats>("0 * * * *")
        .expect("a schedule")
        .timezone("Europe/Paris")
        .expect("a time zone")
}
