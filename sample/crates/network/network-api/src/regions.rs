//! The regions resource: their outlines, PostGIS multipolygons.

use network_models::Region;
use network_models::RegionId;
use zeste::prelude::*;
use zeste::{FilterSet, Resource};

/// A region as it goes out.
#[zeste::serializer(model = Region, fields = all, mandatory(id, name))]
pub struct RegionOut {
    /// Its outline as GeoJSON, asked for (it can be large).
    #[field(on_request)]
    pub shape: _,
    /// The outline's area, in square metres.
    #[annotated(expr = Region::shape().area(), on_request)]
    pub area: Option<Option<f64>>,
    /// The user's levels on the region: its grants and those of the
    /// regions above, down to a restricted one. Asked for.
    #[computed(levels = Region, on_request)]
    pub user_level: Option<LevelSet<network_models::RegionLevel>>,
}

/// What can be written: a name, a parent, an outline in GeoJSON.
#[zeste::input(model = Region, fields = all)]
pub struct RegionIn;

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Region)]
pub struct RegionFilters {
    /// `lng,lat`: the regions whose outline holds the point.
    #[filter(method = covers)]
    pub covers: Option<String>,
}

/// `covers=lng,lat`; a value that is not two numbers matches nothing.
pub fn covers(q: Query<Region>, value: &str) -> Query<Region> {
    let numbers: Vec<f64> = value
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match numbers.as_slice() {
        [lng, lat] => q.filter(Region::shape().covers(*lng, *lat)),
        _ => q.filter(Region::id().eq(RegionId::new(-1))),
    }
}

/// Everyone reads the regions; the staff draws them.
// A tree a front reads whole: its list is not paginated, a bare array of
// every region the filters keep, 500 at most (more is a 400 that asks to
// filter).
// ANCHOR: unpaged
#[derive(Resource)]
#[resource(
    model = Region,
    path = "regions",
    out = RegionOut,
    input = RegionIn,
    filters = RegionFilters,
    pagination = none,
    max_rows = 500
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
#[ordering(by(id, name), default("id"))]
pub struct RegionResource;
// ANCHOR_END: unpaged
