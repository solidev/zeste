//! Station filters: the filterset, and the functions behind its `method`
//! filters.

use network_models::{Region, RegionId, Station, StationId};
use timetable_models::Journey;
use zeste::FilterSet;
use zeste::prelude::*;

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Station)]
pub struct StationFilters {
    #[filter(path = Station::status())]
    pub status: Option<String>,
    #[filter(path = Station::city())]
    pub city: Option<String>,
    /// Stations whose code starts with this text, case-sensitive
    /// (`LIKE 'term%'`), Django's `code__startswith`.
    #[filter(path = Station::code(), lookup = startswith, name = "code__startswith")]
    pub code_prefix: Option<String>,
    /// Stations offering every one of these services.
    #[filter(path = Station::services(), lookup = contains)]
    pub services: Option<Vec<String>>,
    /// Stations offering at least one of them.
    #[filter(path = Station::services(), lookup = overlap)]
    pub any_service: Option<Vec<String>>,
    #[filter(path = Station::platforms(), lookup = ge)]
    pub min_platforms: Option<i64>,
    /// Stations whose desk speaks one of these languages at least: a key
    /// of the JSON column `facilities`, a list.
    #[filter(path = Station::facilities().languages(), lookup = overlaps)]
    pub language: Option<Vec<String>>,
    /// Stations with this many bike places or more.
    #[filter(path = Station::facilities().bike_places(), lookup = ge)]
    pub min_bike_places: Option<i64>,
    /// Stations of a region, or of any region below it.
    #[filter(method = in_region, alias = "in")]
    pub region: Option<RegionId>,
    /// Stations of these regions, or of a region one level below them.
    #[filter(path = Station::region_id(), lookup = under(Region, max_down = 1))]
    pub regions_under: Option<Vec<RegionId>>,
    #[filter(method = has_departures)]
    pub has_departures: Option<bool>,
    /// `lng,lat,km`: the stations at most that far from the point.
    #[filter(method = near)]
    pub near: Option<String>,
}

/// `near=lng,lat,km`; a value that is not three numbers matches nothing.
pub fn near(q: Query<Station>, value: &str) -> Query<Station> {
    let numbers: Vec<f64> = value
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match numbers.as_slice() {
        [lng, lat, km] => q.filter(Station::position().within_meters(*lng, *lat, km * 1000.0)),
        _ => q.filter(Station::id().eq(StationId::new(-1))),
    }
}

/// `region`: the stations of the region and of every region below it.
pub fn in_region(q: Query<Station>, region: RegionId) -> Query<Station> {
    let below = Region::descendants(region);
    q.with(&below)
        .join_cte(&below.r(), Station::region_id().eq(below.c().key()))
}

/// `has_departures`: stations a journey leaves from (or none does).
pub fn has_departures(q: Query<Station>, value: bool) -> Query<Station> {
    let leaving = Query::<Journey>::new()
        .filter(Journey::origin_id().eq(Station::id().outer()))
        .exists();
    q.filter(if value { leaving } else { !leaving })
}
