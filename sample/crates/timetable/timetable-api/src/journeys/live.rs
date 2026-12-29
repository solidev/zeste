//! A journey's changes pushed to the browser as they come: `delay` and the
//! departure signal publish them (`ctx.publish`), `GET
//! /journeys/{id}/live` sends them (server-sent events, named: `moved`,
//! then `left`).

use jiff::Timestamp;
use timetable_models::{Journey, JourneyId, journey_status};
use zeste::api::{ApiError, Ctx};
use zeste::prelude::*;

/// What a journey's live stream tells: where it stands now.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
pub struct Moved {
    pub journey: JourneyId,
    /// `planned` until it leaves: the stream ends then.
    pub status: String,
    pub departs_at: Timestamp,
}

// ANCHOR: events
/// What a journey's live stream sends, each event named: `moved` while it
/// waits (a delay), `left` when it leaves (the stream ends then).
#[derive(Debug, Clone, zeste::SseEvents)]
pub enum JourneyEvent {
    Moved(Moved),
    Left(Moved),
}
// ANCHOR_END: events

impl From<Moved> for JourneyEvent {
    /// `left` once the journey is no longer planned.
    fn from(moved: Moved) -> JourneyEvent {
        match moved.status == journey_status::PLANNED {
            true => JourneyEvent::Moved(moved),
            false => JourneyEvent::Left(moved),
        }
    }
}

/// The topic of a journey's events.
pub fn topic(journey: JourneyId) -> String {
    format!("journey:{journey}")
}

// ANCHOR: tell
/// Tells the journey's listeners where it stands: sent when `ctx`'s
/// transaction commits.
pub async fn tell(ctx: &Ctx, journey: &Journey) -> Result<(), ApiError> {
    let moved = Moved {
        journey: journey.id,
        status: journey.status.clone(),
        departs_at: journey.departs_at,
    };
    ctx.publish(&topic(journey.id), &moved).await
}
// ANCHOR_END: tell
