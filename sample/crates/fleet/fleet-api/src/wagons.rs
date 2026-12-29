//! The wagons: under their train only, `/trains/{train}/wagons`.

use fleet_models::Wagon;
use zeste::Resource;

use crate::trains::{TrainResource, WagonOut};

/// A wagon as the staff writes it. No train: the URL's
/// (`/trains/{train}/wagons`) is set on the insert.
#[zeste::input(model = Wagon, fields = all, exclude(train))]
pub struct WagonIn;

/// A train's wagons, under it only (`flat = false`: no `/wagons`): a
/// wagon belongs to a train. Whoever may see the train reads its wagons;
/// the staff writes them.
#[derive(Resource)]
#[resource(
    model = Wagon,
    path = "wagons",
    out = WagonOut,
    input = WagonIn,
    delete,
    nested(under = TrainResource, by = train_id, flat = false)
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(authenticated, actions(list, retrieve))]
#[ordering(by(id, position), default("position"))]
pub struct WagonResource;
