//! The journeys resource.

use zeste::api::{ApiError, Ctx, Page, PageConfig, Pagination};
use zeste::prelude::*;
use zeste::{Resource, actions};

use super::{JourneyIn, JourneyOut};
use crate::models::{Delay, Journey, JourneyId};

/// What `delay` reads.
#[derive(Debug, serde::Deserialize, zeste::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Late {
    /// How many minutes late it is: 1 or more.
    pub minutes: i32,
}

/// A journey that was late.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct WasLate {
    pub journey: JourneyId,
    pub minutes: i32,
}

/// Everyone reads the journeys; the staff writes them, and their drivers
/// say they are late.
#[derive(Resource)]
#[resource(
    model = Journey,
    path = "journeys",
    out = JourneyOut,
    input = JourneyIn,
    actions,
    pagination = limit_offset
)]
#[rule(staff)]
#[rule(group("drivers"), actions(delay))]
#[rule(anyone, actions(list, retrieve, late))]
#[search(Journey::code(), starts_with)]
#[ordering(by(id, code, departs_at), default("departs_at"))]
pub struct JourneyResource;

#[actions]
impl JourneyResource {
    // ANCHOR: paginate
    /// The delays of more than five minutes, the newest first.
    #[action(GET)]
    pub async fn late(ctx: &Ctx) -> Result<Page<WasLate>, ApiError> {
        let query = Query::<Delay>::new()
            .filter(Delay::minutes().gt(5))
            .order_by([Delay::reported().desc()]);
        let config = PageConfig::DEFAULT.by(Pagination::Cursor);
        let page = ctx.paginate(query, config).await?;
        Ok(page.map(|delay| WasLate {
            journey: delay.journey_id,
            minutes: delay.minutes,
        }))
    }
    // ANCHOR_END: paginate

    /// Says that the journey is late.
    #[action(POST, status = 201)]
    pub async fn delay(
        ctx: &Ctx,
        journey: Journey,
        #[body] late: Late,
    ) -> Result<WasLate, ApiError> {
        if late.minutes < 1 {
            return Err(ApiError::field_unchecked("minutes", "1 or more."));
        }
        let insert = Insert::<Delay>::new()
            .value(Delay::journey_id(), journey.id)
            .value(Delay::minutes(), late.minutes);
        let delay = ctx.db.insert(&insert).await?;
        Ok(WasLate {
            journey: delay.journey_id,
            minutes: delay.minutes,
        })
    }
}
