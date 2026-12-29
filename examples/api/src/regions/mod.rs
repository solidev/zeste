//! The regions: a short list a front end reads whole.

use zeste::Resource;

use crate::models::Region;

/// A region as it goes out.
#[zeste::serializer(model = Region, fields = all, mandatory(id, name))]
pub struct RegionOut;

/// What can be written of a region.
#[zeste::input(model = Region, fields = all)]
pub struct RegionIn;

/// Everyone reads the regions, as a bare array; the staff writes them.
#[derive(Resource)]
#[resource(
    model = Region,
    path = "regions",
    out = RegionOut,
    input = RegionIn,
    pagination = none,
    max_rows = 200
)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
#[ordering(by(id, name), default("name"))]
pub struct RegionResource;
