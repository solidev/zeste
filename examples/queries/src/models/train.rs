//! The trains.

use zeste::prelude::*;

/// A train.
#[derive(Debug, Clone, Model)]
#[model(table = "railway_train")]
pub struct Train {
    pub id: TrainId,
    #[column(max_length = 10, unique)]
    pub number: String,
}
