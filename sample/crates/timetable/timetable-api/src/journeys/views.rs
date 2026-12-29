//! The journeys resource: its rules, its checks and its actions.

use booking_ops::Room;
use jiff::SignedDuration;
use network_models::StationId;
use timetable_models::{Journey, JourneyColumn, journey_status};
use zeste::api::resource::{Writes, write_error};
use zeste::api::{ApiError, Ctx, QueryParams, Sse, resource};
use zeste::prelude::*;
use zeste::{Resource, actions};

use super::filters::JourneyFilters;
use futures_util::StreamExt as _;

use super::live::{self, JourneyEvent, Moved};
use super::serializers::{JourneyIn, JourneyInField, JourneyOut};

/// The body of `delay`.
#[derive(Debug, serde::Deserialize, zeste::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Delay {
    /// How many minutes later it leaves: 1 to 1440.
    pub minutes: i64,
}

/// Everyone reads the timetable; the staff writes it, and the drivers say
/// when a journey is late.
#[derive(Resource)]
#[resource(
    model = Journey,
    path = "journeys",
    out = JourneyOut,
    filters = JourneyFilters,
    input = JourneyIn,
    delete,
    hooks,
    actions
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve, rooms))]
#[rule(group("drivers"), actions(delay))]
#[rule(authenticated, actions(live))]
#[search(Journey::code(), starts_with)]
#[ordering(by(id, code, departs_at), default("departs_at"))]
pub struct JourneyResource;

/// What the fields of a journey must be together.
fn coherent(
    origin: StationId,
    destination: StationId,
    journey: (&Journey, &JourneyIn),
) -> Result<(), ApiError> {
    let (current, input) = journey;
    if origin == destination {
        return Err(ApiError::field(
            JourneyInField::Destination,
            "A journey goes somewhere else.",
        ));
    }
    let departs = input.departs_at.unwrap_or(current.departs_at);
    let arrives = input.arrives_at.unwrap_or(current.arrives_at);
    if arrives <= departs {
        return Err(ApiError::field(
            JourneyInField::ArrivesAt,
            "A journey arrives after it leaves.",
        ));
    }
    Ok(())
}

impl Writes for JourneyResource {
    async fn creating(
        _ctx: &Ctx,
        input: &JourneyIn,
        insert: Insert<Journey>,
    ) -> Result<Insert<Journey>, ApiError> {
        // The input has checked that each required field is there.
        if input.origin_id == input.destination_id {
            return Err(ApiError::field(
                JourneyInField::Destination,
                "A journey goes somewhere else.",
            ));
        }
        if input.arrives_at <= input.departs_at {
            return Err(ApiError::field(
                JourneyInField::ArrivesAt,
                "A journey arrives after it leaves.",
            ));
        }
        Ok(insert)
    }

    async fn updating(
        _ctx: &Ctx,
        current: &Journey,
        input: &JourneyIn,
        _partial: bool,
        update: Update<Journey>,
    ) -> Result<Update<Journey>, ApiError> {
        coherent(
            input.origin_id.unwrap_or(current.origin_id),
            input.destination_id.unwrap_or(current.destination_id),
            (current, input),
        )?;
        Ok(update)
    }
}

#[actions]
impl JourneyResource {
    /// What each wagon of the journey has left.
    ///
    /// `kind` keeps the wagons of that kind; `free_only` those with room.
    /// Both come from the query string, read as their types.
    #[action(GET)]
    pub async fn rooms(
        ctx: &Ctx,
        journey: Journey,
        #[query] kind: Option<String>,
        #[query(default = false)] free_only: bool,
    ) -> Result<Vec<Room>, ApiError> {
        let rooms = booking_ops::rooms(&ctx.db, &journey).await?;
        Ok(rooms
            .into_iter()
            .filter(|room| kind.as_ref().is_none_or(|kind| *kind == room.kind))
            .filter(|room| !free_only || room.free > 0)
            .collect())
    }

    /// Where the journey stands, as it changes (server-sent events,
    /// `moved` for a delay, `left` for its departure). The stream ends
    /// when it leaves.
    #[action(GET, sse)]
    pub async fn live(ctx: &Ctx, journey: Journey) -> Result<Sse<JourneyEvent>, ApiError> {
        let events = ctx.events::<Moved>(&live::topic(journey.id)).await?;
        let events = events.into_stream().map(JourneyEvent::from);
        let left = |event: &JourneyEvent| matches!(event, JourneyEvent::Left(_));
        Ok(Sse::new(events).until(left))
    }

    /// Moves a journey that has not left by a number of minutes: its
    /// departure, its arrival and its stops. Answers the journey as it is
    /// afterwards.
    #[action(POST)]
    pub async fn delay(
        ctx: &Ctx,
        journey: Journey,
        #[body] delay: Delay,
    ) -> Result<JourneyOut, ApiError> {
        if journey.status != journey_status::PLANNED {
            return Err(ApiError::BadRequest(
                format!("The journey is {}: it cannot be delayed.", journey.status).into(),
            ));
        }
        if !(1..=24 * 60).contains(&delay.minutes) {
            // The body of an action, not an input: its field by its name.
            return Err(ApiError::field_unchecked(
                "minutes",
                "A number of minutes from 1 to 1440.",
            ));
        }
        let by = SignedDuration::from_mins(delay.minutes);
        let moved = delayed(ctx, &journey, by).await?;
        live::tell(ctx, &moved).await?;
        resource::serialize_one::<JourneyResource>(ctx, (), moved, &QueryParams::default()).await
    }
}

/// The journey later by `by`. Its stops follow: `update` runs the model's
/// hook (`MoveStops`), in the same transaction as the update.
async fn delayed(ctx: &Ctx, journey: &Journey, by: SignedDuration) -> Result<Journey, ApiError> {
    let mut moved = journey.clone();
    moved.departs_at += by;
    moved.arrives_at += by;
    moved
        .update(
            &ctx.db,
            &[JourneyColumn::DepartsAt, JourneyColumn::ArrivesAt],
        )
        .await
        .map_err(write_error)?;
    Ok(moved)
}
