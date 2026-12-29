//! The trains resource.

use zeste::{FilterSet, Resource};

use super::service;
use crate::models::{Train, TrainKind};
use crate::shared::at_station;

// ANCHOR: serializer
#[zeste::serializer(model = Train, fields = all, mandatory(id))]
pub struct TrainOut {
    #[nested(key = station_id, on_request)]
    pub station_details: Option<crate::stations::StationBrief>,
}
// ANCHOR_END: serializer

// ANCHOR: input
#[zeste::input(model = Train, fields = all, exclude(created, flags))]
pub struct TrainIn {
    #[input(normalize = str::to_uppercase)]
    pub number: _,
}
// ANCHOR_END: input

// ANCHOR: open-group
#[zeste::with_fields(at_station(Root = Train))]
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Train)]
pub struct TrainFilters {
    #[filter(path = Train::kind())]
    pub kind: Option<TrainKind>,
}
// ANCHOR_END: open-group

// ANCHOR: resource
/// Everyone signed in reads the trains; the staff writes them.
#[derive(Resource)]
#[resource(
    model = Train,
    path = "trains",
    out = TrainOut,
    input = TrainIn,
    filters = TrainFilters,
    actions(service::Service)
)]
#[rule(staff)]
#[rule(authenticated, actions(list, retrieve))]
#[ordering(by(id, number), default("number"))]
pub struct TrainResource;
// ANCHOR_END: resource
