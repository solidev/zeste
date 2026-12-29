//! Reservation filters.

use booking_models::{Reservation, ReservationStatus};
use fleet_models::WagonId;
use timetable_models::JourneyId;
use zeste::FilterSet;
use zeste::api::Ctx;
use zeste::prelude::*;

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Reservation)]
pub struct ReservationFilters {
    #[filter(path = Reservation::status())]
    pub status: Option<ReservationStatus>,
    #[filter(path = Reservation::journey_id())]
    pub journey: Option<JourneyId>,
    #[filter(path = Reservation::wagon_id())]
    pub wagon: Option<WagonId>,
    /// `passenger` or `goods`.
    #[filter(method = of_kind)]
    pub kind: Option<String>,
    /// `true`: only the reservations the user made (the staff see every
    /// one otherwise).
    // The method reads who asks: `ctx`.
    #[filter(method = mine, ctx)]
    pub mine: Option<bool>,
}

/// `mine`: a filter that reads the request, here its user.
pub fn mine(q: Query<Reservation>, mine: bool, ctx: &Ctx) -> Query<Reservation> {
    match ctx.user.as_ref() {
        Some(user) if mine => q.filter(Reservation::booked_by_id().eq(user.id)),
        _ => q,
    }
}

pub fn of_kind(q: Query<Reservation>, kind: &str) -> Query<Reservation> {
    match kind {
        "passenger" => q.filter(Reservation::passenger_id().is_not_null()),
        "goods" => q.filter(Reservation::goods_id().is_not_null()),
        _ => q,
    }
}
