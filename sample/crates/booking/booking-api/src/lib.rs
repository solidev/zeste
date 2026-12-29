//! The resources of booking.

pub mod reservations;

/// The API of this domain: its resources, mounted by the application.
pub fn api() -> zeste::api::Api {
    zeste::api::Api::new("booking")
        .title("Booking")
        .resource::<reservations::ReservationResource>()
}
