//! The stations: `GET` and `POST /stations`, `GET`, `PUT`, `PATCH` and
//! `DELETE /stations/{id}`.

mod serializers;
mod views;

pub use serializers::{StationIn, StationOut};
pub use views::StationResource;
