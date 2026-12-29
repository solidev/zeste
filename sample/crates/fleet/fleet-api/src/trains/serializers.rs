//! Train serializers.

use fleet_models::{Train, Wagon};
use network_shared::StationBrief;
use zeste::FilterSet;

/// A wagon as its train shows it.
#[zeste::serializer(model = Wagon, fields = all, mandatory(id))]
pub struct WagonOut {
    /// Its train: staff only (a field's own rule, wherever the wagon goes
    /// out).
    #[field(readable(staff))]
    pub train_id: _,
}

/// What a train's wagons can be filtered by, in parentheses:
/// `wagons_details(kind=freight)`.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Wagon)]
pub struct WagonFilters {
    #[filter(path = Wagon::kind())]
    pub kind: Option<String>,
    /// At these places in the train.
    #[filter(path = Wagon::position())]
    pub positions: Option<Vec<i32>>,
}

#[zeste::serializer(model = Train, fields = all, mandatory(id, number))]
pub struct TrainOut {
    /// The station the train is kept at: a serializer of another domain,
    /// shared by it.
    #[nested(key = depot_id, fields(id, code, name), on_request)]
    pub depot_details: Option<StationBrief>,

    /// The wagons, loaded for the whole page when asked. A request may add
    /// `train` inside, filter, order and search them.
    #[nested(
        many,
        by = Wagon::train_id(),
        fields(id, position, kind, capacity),
        allow(train),
        filters = WagonFilters,
        ordering(by(position, capacity)),
        search(Wagon::kind()),
        on_request
    )]
    pub wagons_details: Option<Vec<WagonOut>>,

    #[annotated(expr = Train::wagons().count(), on_request)]
    pub wagons_count: Option<i64>,

    /// The seats of its passenger wagons: a sum with a condition. Null for
    /// a train without any.
    #[annotated(
        expr = Train::wagons().filter(|w| w.kind().ne("freight")).sum(|w| w.capacity()),
        on_request
    )]
    pub seats: Option<Option<i64>>,
}

/// What can be written on a train.
#[zeste::input(model = Train, fields = all)]
pub struct TrainIn {
    #[input(choices("passenger", "freight"))]
    pub kind: _,
    #[input(choices("active", "maintenance", "retired"))]
    pub status: _,
}
