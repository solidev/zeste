//! Cancelling a reservation: a set of the resource's actions.

use booking_models::Reservation;
use booking_ops::Refused;
use zeste::actions;
use zeste::api::{ApiError, Ctx, QueryParams, resource};

use super::ReservationOut;
use super::views::{ReservationMode, ReservationResource, refused};

#[actions(set = Cancel)]
impl ReservationResource {
    // ANCHOR: throttle
    /// Cancels the reservation: its place is free again. Answers the
    /// reservation as it is afterwards. Ten a minute per user, in a budget
    /// of its own. One cancelled already is a 409.
    #[action(POST, throttle(user = "10/minute"), answers(409))]
    pub async fn cancel(
        ctx: &Ctx,
        mode: ReservationMode,
        reservation: Reservation,
    ) -> Result<ReservationOut, ApiError> {
        let cancelled = booking_ops::cancel(&ctx.db, reservation.id)
            .await
            .map_err(|refusal| match refusal {
                // What the request asks conflicts with the row's state.
                Refused::AlreadyCancelled => {
                    ApiError::Response(409, serde_json::json!({ "detail": refusal.to_string() }))
                }
                refusal => refused(refusal),
            })?;
        let params = QueryParams::default();
        resource::serialize_one::<ReservationResource>(ctx, mode, cancelled, &params).await
    }
    // ANCHOR_END: throttle
}
