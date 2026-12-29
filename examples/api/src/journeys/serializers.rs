//! What goes out of a journey, and what can be written.

use std::collections::HashMap;

use jiff::Timestamp;
use zeste::Serializer;
use zeste::api::{ApiError, Ctx};
use zeste::prelude::*;

use crate::models::{Delay, Journey, JourneyId, StationId, TrainId};
use crate::stations::StationBrief;
use crate::trains::TrainOut;

/// A delay of a journey.
#[zeste::serializer(model = Delay, fields = all, mandatory(id))]
pub struct DelayOut;

// ANCHOR: serializer
#[derive(Debug, Clone, Serializer)]
#[serializer(model = Journey)]
pub struct JourneyOut {
    #[field(mandatory)]
    pub id: Option<JourneyId>,
    pub code: Option<String>,
    #[field(name = "train", mandatory)]
    pub train_id: Option<TrainId>,
    pub origin_id: Option<StationId>,
    pub departs_at: Option<Timestamp>,
    pub departed: Option<bool>,
    #[nested(key = train_id, fields(id, number), on_request)]
    pub train_details: Option<TrainOut>,
    #[nested(key = origin_id, on_request)]
    pub origin_details: Option<StationBrief>,
    #[nested(many, by = Delay::journey_id(), on_request)]
    pub delays_details: Option<Vec<DelayOut>>,
    /// How many minutes late it is.
    #[computed(loader = minutes_late, key = id, reads(Delay))]
    pub late: Option<i32>,
}

/// The longest delay said of each journey of the page: one query.
async fn minutes_late(
    ctx: &Ctx,
    journeys: Vec<JourneyId>,
) -> Result<HashMap<JourneyId, i32>, ApiError> {
    let query = Query::<Delay>::new()
        .filter(Delay::journey_id().in_(journeys))
        .order_by([Delay::minutes().asc()])
        .select((Delay::journey_id(), Delay::minutes()));
    Ok(ctx.db.rows(&query).await?.into_iter().collect())
}
// ANCHOR_END: serializer

/// What can be written of a journey: it has not left yet.
#[zeste::input(model = Journey, fields = all, exclude(departed))]
pub struct JourneyIn;
