//! The wagons of the trains.

use zeste::prelude::*;

use super::{Train, TrainId};

/// A wagon.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_wagon")]
pub struct Wagon {
    pub id: WagonId,
    #[fk(Train, on_delete = cascade)]
    pub train_id: TrainId,
    /// `seats`, `sleeper`, `restaurant`.
    #[column(max_length = 10)]
    pub kind: String,
    pub capacity: i32,
}
