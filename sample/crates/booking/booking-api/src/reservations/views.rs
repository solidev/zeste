//! The reservations resource: its permission modes, its rules, what a
//! creation checks. Its actions are in sets of their own files:
//! `cancel.rs`, `downloads.rs` (its ticket, its scans read), `uploads.rs`
//! (its scans sent).

use booking_models::{Reservation, ReservationId, ReservationStatus};
use booking_ops::{Refused, Request};
use zeste::Resource;
use zeste::api::resource::Writes;
use zeste::api::{ApiError, Ctx, Identity};
use zeste::prelude::*;

use super::filters::ReservationFilters;
use super::serializers::{ReservationIn, ReservationInField, ReservationOut};
use super::{cancel, downloads, uploads};

/// The permission modes of reservations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservationMode {
    /// The staff: every reservation, every field.
    Full,
    /// A signed-in user: the reservations they made, the cancelled ones
    /// only by their URL (`own`).
    Own,
}

/// A reservation is made, read and cancelled; it is not changed (no rule
/// allows `update`).
///
/// Its list is read by a cursor (`?cursor=…`): the reservations grow by
/// the thousands a day, the newest first, and a page deep in costs what
/// the first one does. Ordered by its key (`-id`) by default, which the
/// primary key's index serves; by `created` or `code`, each a column.
#[derive(Resource)]
#[resource(
    model = Reservation,
    path = "reservations",
    out = ReservationOut,
    filters = ReservationFilters,
    input = ReservationIn,
    delete,
    mode = ReservationMode,
    // `creating` writes the code, which a creation needs.
    hooks,
    hooks_write(code),
    // Its actions, a set per file.
    actions(cancel::Cancel, downloads::Downloads, uploads::ScanUploads),
    pagination = cursor,
    // A journey's reservations: `/journeys/{journey}/reservations`.
    nested(under = timetable_api::journeys::JourneyResource, by = journey_id)
)]
#[rule(superuser, mode = ReservationMode::Full)]
#[rule(
    staff,
    actions(list, retrieve, create, destroy, cancel, ticket, scan, scans),
    mode = ReservationMode::Full
)]
#[rule(
    authenticated,
    actions(list, retrieve, create, cancel, ticket, scan, scans),
    mode = ReservationMode::Own
)]
#[mode(ReservationMode::Full, query = Query::new())]
#[mode(ReservationMode::Own, query = own(ctx, user), hide(booked_by))]
#[search(Reservation::code(), starts_with)]
#[ordering(by(id, code, created), default("-id"))]
pub struct ReservationResource;

/// The reservations a user sees in `Own` mode: the ones they made. Their
/// list leaves out those cancelled, which a retrieve still shows: a link
/// to a cancelled reservation says it is cancelled, it is not a 404.
///
/// A mode's query is every action's, and `action_is!` says which one
/// runs. Only `list` is narrowed: `cancel` reads its object through the
/// same query, and cancelling one again must say "already cancelled".
fn own(ctx: &Ctx, user: &Identity) -> Query<Reservation> {
    let made = Reservation::made_by(user);
    if zeste::action_is!(ctx, ReservationResource, "list") {
        made.filter(Reservation::status().ne(ReservationStatus::Cancelled))
    } else {
        made
    }
}

/// A refusal of the domain as the API says it: on the field it is about
/// when there is one.
pub(super) fn refused(refusal: Refused) -> ApiError {
    // The domain says what its refusal is about; which field of the
    // request that is, is said here, where the input is known.
    let field = match &refusal {
        Refused::NotFound => return ApiError::NotFound,
        Refused::Closed(_) => Some(ReservationInField::Journey),
        Refused::Wagon | Refused::Kind | Refused::Full(_) => Some(ReservationInField::Wagon),
        Refused::Seat | Refused::SeatTaken => Some(ReservationInField::Seat),
        _ => None,
    };
    match (field, refusal) {
        (_, Refused::Database(e)) => ApiError::Database(e),
        (Some(field), refusal) => ApiError::field(field, refusal.to_string()),
        (None, refusal) => ApiError::BadRequest(refusal.to_string().into()),
    }
}

/// A code nobody else has: the time, to the microsecond, in base 36.
fn new_code() -> String {
    let mut left = jiff::Timestamp::now().as_microsecond().unsigned_abs();
    let mut code = Vec::new();
    while left > 0 {
        code.push(char::from_digit((left % 36) as u32, 36).unwrap_or('0'));
        left /= 36;
    }
    let code: String = code.into_iter().rev().collect();
    format!("R{}", code.to_uppercase())
}

impl Writes for ReservationResource {
    /// Runs in the creation's transaction: the room is checked and kept
    /// until the reservation is written.
    async fn creating(
        ctx: &Ctx,
        input: &ReservationIn,
        insert: Insert<Reservation>,
    ) -> Result<Insert<Reservation>, ApiError> {
        let user = ctx.user.as_ref().ok_or(ApiError::Unauthorized)?;
        let (Some(journey), Some(wagon)) = (input.journey_id, input.wagon_id) else {
            return Err(ApiError::BadRequest("A journey and a wagon.".into()));
        };
        let request = Request {
            journey,
            wagon,
            passenger: input.passenger_id.flatten(),
            goods: input.goods_id.flatten(),
            seat: input.seat.flatten(),
        };
        booking_ops::check(&ctx.db, request)
            .await
            .map_err(refused)?;
        Ok(insert
            .value(Reservation::code(), new_code())
            .value(Reservation::booked_by_id(), user.id))
    }

    /// A new reservation is confirmed by mail, when the application has a
    /// mailer and the user an address. With the jobs plugin, the mail is
    /// queued in the creation's transaction: sent once it commits, by a
    /// worker. Without it, it is sent now.
    async fn saved(
        ctx: &Ctx,
        id: ReservationId,
        _input: &ReservationIn,
        created: bool,
    ) -> Result<(), ApiError> {
        let Some(mailer) = ctx.service::<zeste::mail::Mailer>() else {
            return Ok(());
        };
        if !created {
            return Ok(());
        }
        // The reservation's code, its journey's, who booked it and their
        // address: one query, through the relations, each column read
        // with its type.
        let query = Query::<Reservation>::new()
            .filter(Reservation::id().eq(id))
            .select((
                Reservation::code(),
                Reservation::journey().code(),
                Reservation::booked_by().username(),
                Reservation::booked_by().email(),
            ));
        let rows = ctx.db.rows(&query).await?;
        // No mail when nobody booked it, or they have no address.
        let Some((code, journey, Some(username), Some(email))) = rows.into_iter().next() else {
            return Ok(());
        };
        let message = mailer
            .message(
                "reservation_confirmed",
                serde_json::json!({ "code": code, "journey": journey, "username": username }),
            )?
            .to(&email)
            .tag("reservation")
            .reference(&format!("reservation:{id}"));
        match ctx.service::<zeste::jobs::Jobs>() {
            Some(_) => {
                mailer.queue(ctx, message).await?;
            }
            None => {
                mailer.send(&ctx.db, message).await?;
            }
        }
        Ok(())
    }
}
