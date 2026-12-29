//! Taking a train out of service, and back: a set of the trains' actions,
//! in a file of its own.

use zeste::actions;
use zeste::api::{ApiError, Ctx, QueryParams, resource};

use super::{TrainOut, TrainResource};
use crate::models::{Train, TrainColumn};

/// The flag of a train out of service.
const STOPPED: &str = "stopped";

// ANCHOR: set
#[actions(set = Service)]
impl TrainResource {
    /// Takes the train out of service.
    #[action(POST)]
    pub async fn stop(ctx: &Ctx, train: Train) -> Result<TrainOut, ApiError> {
        flagged(ctx, train, true).await
    }

    /// Puts it back.
    #[action(POST)]
    pub async fn start(ctx: &Ctx, train: Train) -> Result<TrainOut, ApiError> {
        flagged(ctx, train, false).await
    }
}
// ANCHOR_END: set

/// The train with its flag set or not, as a retrieve answers it.
async fn flagged(ctx: &Ctx, mut train: Train, stopped: bool) -> Result<TrainOut, ApiError> {
    train.flags.retain(|flag| flag != STOPPED);
    if stopped {
        train.flags.push(STOPPED.to_owned());
    }
    train.update(&ctx.db, &[TrainColumn::Flags]).await?;
    resource::serialize_one::<TrainResource>(ctx, (), train, &QueryParams::default()).await
}
