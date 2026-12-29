//! The reservations resource: who sees which, booking, cancelling.

use zeste::api::resource::{self, Writes};
use zeste::api::{ApiError, Ctx, Identity, QueryParams};
use zeste::prelude::*;
use zeste::{Resource, action_is, actions};

use super::{ReservationIn, ReservationOut};
use crate::models::{JourneyId, Reservation, ReservationColumn, Status};

/// Who a request is, to the reservations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservationMode {
    /// The staff: every reservation, changed too.
    Full,
    /// The controllers: every one, not who booked it.
    Read,
    /// A signed-in user: their own.
    Own,
}

// ANCHOR: resource
#[derive(Resource)]
#[resource(model = Reservation, path = "reservations", out = ReservationOut,
           input = ReservationIn, mode = ReservationMode, delete,
           hooks, hooks_write(booked_by), actions, pagination = cursor)]
#[rule(staff, mode = ReservationMode::Full)]
#[rule(group("controllers"), actions(list, retrieve), mode = ReservationMode::Read)]
#[rule(authenticated, actions(list, retrieve, create, cancel), mode = ReservationMode::Own)]
#[mode(ReservationMode::Full, query = Query::new())]
#[mode(ReservationMode::Read, query = Query::new(), hide(booked_by))]
#[mode(ReservationMode::Own, query = own(ctx, user))]
#[ordering(by(id, created), default("-id"))]
pub struct ReservationResource;
// ANCHOR_END: resource

// ANCHOR: action-is
/// A user's reservations: their list leaves out those cancelled, which
/// their address still answers.
fn own(ctx: &Ctx, user: &Identity) -> Query<Reservation> {
    let made = Reservation::made_by(user);
    if action_is!(ctx, ReservationResource, "list") {
        made.filter(Reservation::status().ne(Status::Cancelled))
    } else {
        made
    }
}
// ANCHOR_END: action-is

impl Writes for ReservationResource {
    /// Who books is the request's user.
    async fn creating(
        ctx: &Ctx,
        _input: &ReservationIn,
        insert: Insert<Reservation>,
    ) -> Result<Insert<Reservation>, ApiError> {
        let user = ctx.user.as_ref().ok_or(ApiError::Unauthorized)?;
        Ok(insert.value(Reservation::booked_by_id(), user.id))
    }
}

// ANCHOR: actions
#[actions]
impl ReservationResource {
    /// How many seats of a journey are booked, `GET /reservations/booked/3`.
    #[action(GET, path = "booked/{journey}")]
    pub async fn booked(ctx: &Ctx, #[path] journey: JourneyId) -> Result<i64, ApiError> {
        let booked = Query::<Reservation>::new()
            .filter(Reservation::journey_id().eq(journey))
            .filter(Reservation::status().eq(Status::Booked));
        Ok(ctx.db.count(&booked).await?)
    }

    /// Cancels a reservation: its seat is free again.
    // ANCHOR: throttle
    #[action(POST, throttle(user = "5/minute"))]
    // ANCHOR_END: throttle
    pub async fn cancel(
        ctx: &Ctx,
        mode: ReservationMode,
        mut reservation: Reservation,
    ) -> Result<ReservationOut, ApiError> {
        reservation.status = Status::Cancelled;
        reservation
            .update(&ctx.db, &[ReservationColumn::Status])
            .await?;
        let params = QueryParams::default();
        resource::serialize_one::<ReservationResource>(ctx, mode, reservation, &params).await
    }
}
// ANCHOR_END: actions
