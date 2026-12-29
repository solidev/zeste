//! What the signalling system tells the timetable: an endpoint.

// ANCHOR: endpoint
use timetable_models::{Journey, JourneyId, journey_status};
use zeste::api::{ApiError, Ctx};
use zeste::endpoint;
use zeste::prelude::*;

/// What the signalling system sends when a train leaves.
#[derive(Debug, serde::Deserialize, zeste::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Departure {
    /// The journey's code: `J100`.
    pub journey: String,
}

/// The journey, running.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Running {
    pub journey: JourneyId,
    pub status: String,
}

// ANCHOR: throttle
/// The signalling system calls this when a train leaves: its journey is
/// running. Never throttled: a train does not wait.
#[endpoint(
    POST,
    path = "signals/departed",
    rule(staff),
    title = "Departure signals",
    throttle(none)
)]
// ANCHOR_END: throttle
pub async fn departed(ctx: &Ctx, #[body] departure: Departure) -> Result<Running, ApiError> {
    let found = Query::<Journey>::new().filter(Journey::code().eq(departure.journey));
    let mut journey = ctx.db.first(&found).await?.ok_or(ApiError::NotFound)?;
    if journey.status != journey_status::PLANNED {
        return Err(ApiError::field_unchecked(
            "journey",
            "Only a planned journey leaves.",
        ));
    }
    journey.status = journey_status::RUNNING.to_owned();
    journey.save(&ctx.db).await?;
    // Its live stream told (and ended: it left).
    crate::journeys::live::tell(ctx, &journey).await?;
    Ok(Running {
        journey: journey.id,
        status: journey.status,
    })
}
// ANCHOR_END: endpoint
