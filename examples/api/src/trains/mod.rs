//! The trains, `/trains`, and their wagons, `/trains/{train}/wagons`.

mod service;
mod views;
mod wagons;

pub use service::Service;
pub use views::{TrainFilters, TrainIn, TrainOut, TrainResource};
pub use wagons::{WagonIn, WagonOut, WagonResource};
