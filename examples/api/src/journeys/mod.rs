//! The journeys, `/journeys`: read by everyone, said to be late by their
//! drivers.

mod board;
mod serializers;
mod views;

pub use board::{BoardOut, BoardResource};
pub use serializers::{DelayOut, JourneyIn, JourneyOut};
pub use views::JourneyResource;
