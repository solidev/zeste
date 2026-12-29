//! The reservations, `/reservations`: each user's own, the controllers
//! reading every one.

mod serializers;
mod views;

pub use serializers::{ReservationIn, ReservationOut};
pub use views::{ReservationMode, ReservationResource};
