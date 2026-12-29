//! The trains resource.

use fleet_models::Train;
use zeste::Resource;

use super::filters::TrainFilters;
use super::serializers::{TrainIn, TrainOut};

/// Signed-in users read the trains; the staff writes them.
///
/// Its list is cut by limit and offset (`?limit=20&offset=40`), for the
/// fleet's grid, which scrolls by rows.
#[derive(Resource)]
#[resource(
    model = Train,
    path = "trains",
    out = TrainOut,
    pagination = limit_offset,
    filters = TrainFilters,
    input = TrainIn,
    delete,
    // For the cache plugin: answers kept 30 s, one per rule (every
    // signed-in user reads the same trains).
    options(cache_ttl = 30, cache_by = "mode")
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(authenticated, actions(list, retrieve))]
#[search(Train::name(), unaccent)]
#[search(Train::number(), starts_with)]
#[ordering(by(id, number, name), default("number"))]
pub struct TrainResource;
