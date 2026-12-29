//! Train filters.

use fleet_models::Train;
use network_models::StationId;
use zeste::FilterSet;

#[derive(Debug, Default, FilterSet)]
// `?line=` was a filter once: refused with a 400, not ignored (an
// unknown parameter is), so that no client reads every train for a line's.
#[filterset(model = Train, refuse(line))]
pub struct TrainFilters {
    #[filter(path = Train::kind())]
    pub kind: Option<String>,
    /// One of these statuses.
    #[filter(path = Train::status(), alias = "status")]
    pub statuses: Option<Vec<String>>,
    #[filter(path = Train::depot_id())]
    pub depot: Option<StationId>,
}
