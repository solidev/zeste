//! The wagons, under their train or by themselves.

use zeste::Resource;

use super::TrainResource;
use crate::models::Wagon;

/// A wagon as it goes out.
#[zeste::serializer(model = Wagon, fields = all, mandatory(id))]
pub struct WagonOut;

/// What can be written of a wagon.
#[zeste::input(model = Wagon, fields = all)]
pub struct WagonIn {
    #[input(min = 1)]
    pub seats: _,
}

// ANCHOR: nested
#[derive(Resource)]
#[resource(model = Wagon, path = "wagons", out = WagonOut, input = WagonIn,
           nested(under = TrainResource, by = train_id))]
#[rule(staff)]
#[rule(authenticated, actions(list, retrieve))]
#[ordering(by(id, position), default("position"))]
pub struct WagonResource;
// ANCHOR_END: nested
