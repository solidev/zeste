//! Station serializers: what goes out, and what can be written.

use std::collections::HashMap;

use network_models::{Region, RegionId, Station, StationId};
use network_shared::relations::StationManager as _;
use zeste::api::{ApiError, Ctx};
use zeste::prelude::*;
use zeste::query::func;

use super::filters::StationFilters;
// The relations other domains give the stations: the journeys that leave
// from one, declared where the journeys are.
use timetable_models::StationDepartures as _;

/// A region as a station shows it.
#[zeste::serializer(model = Region, fields(id, name, parent), mandatory(id, name))]
pub struct RegionOut;

// Every column of the station, each typed and documented by the model (a
// nullable one an `Option<Option<T>>`: selected, then NULL; a key under
// its relation's name, `region`), then the fields of other kinds below.
// `departures` stands for the two counts; a name starting with `region_`
// that is not a field (`region_name`, a client's computed column) brings
// `region_details` (the book, Serializers).
#[zeste::serializer(
    model = Station,
    fields = all,
    mandatory(id, code, name, status),
    alias(departures = (departures_count, planned_departures)),
    prefix(region_ = region_details),
    // `near_km` reads the `near` filter's value.
    parameters(StationFilters),
)]
pub struct StationOut {
    /// The manager's user name; absent for a station without a manager.
    // `skip_null`: DRF leaves out a field whose dotted source goes through
    // a null key (`source="manager.username"`); so does this.
    #[annotated(expr = Station::manager().username(), skip_null, on_request)]
    pub manager_name: Option<Option<String>>,

    /// The region, loaded for the whole page when asked.
    #[nested(key = region_id, fields(id, name), allow(parent), on_request)]
    pub region_details: Option<RegionOut>,

    // ANCHOR: region_level
    /// The user's levels on the station's region (the region's grants, down
    /// its tree): what the station's editors may do, asked for.
    #[computed(levels = network_models::Region, by = region_id, on_request)]
    pub region_level: Option<LevelSet<network_models::RegionLevel>>,
    // ANCHOR_END: region_level
    /// The names of the regions the station is in, from the country down:
    /// computed for the whole page by one query on the tree.
    #[computed(loader = region_path, key = region_id, on_request, reads(Region))]
    pub region_path: Option<Vec<String>>,

    /// The distance to `near`'s point, in whole kilometres; never without
    /// `near`.
    // `default_with`: on request, but on by default when the request has
    // `near`. `optional`: no value without `near`, so no key either.
    #[computed(loader = near_km, key = id, optional, on_request, default_with = "near", reads())]
    pub near_km: Option<i64>,

    /// How many journeys leave from the station: counted by the database
    /// for the whole page, when asked.
    #[annotated(expr = Station::departures().count(), on_request)]
    pub departures_count: Option<i64>,

    /// Those still to come: an aggregate with a condition.
    #[annotated(
        expr = Station::departures().filter(|j| j.status().eq("planned")).count(),
        on_request
    )]
    pub planned_departures: Option<i64>,

    /// `large`, `medium` or `small`, by its platforms: a conditional
    /// value (`CASE WHEN …`) computed by the database.
    #[annotated(
        expr = func::case::<String>()
            .when(Station::platforms().ge(20), "large")
            .when(Station::platforms().ge(8), "medium")
            .default("small"),
        on_request
    )]
    pub size: Option<String>,
}

/// The names of each region's ancestors and its own, from the root.
async fn region_path(
    ctx: &Ctx,
    ids: Vec<RegionId>,
) -> Result<HashMap<RegionId, Vec<String>>, ApiError> {
    let up = Region::ancestors_of(ids);
    let select = Query::<Region>::new()
        .with(&up)
        .join_cte(&up.r(), Region::id().eq(up.c().key()))
        .select((up.c().start(), Region::name()))
        .order_by([up.c().start().asc(), up.c().height().desc()]);
    let rows = ctx.db.rows(&select).await?;
    let mut out: HashMap<RegionId, Vec<String>> = HashMap::new();
    for (start, name) in rows {
        out.entry(start).or_default().push(name);
    }
    Ok(out)
}

/// `near_km`, for the page: from `near=<lng>,<lat>,<km>` (the filter's),
/// nothing without it.
async fn near_km(ctx: &Ctx, ids: Vec<StationId>) -> Result<HashMap<StationId, i64>, ApiError> {
    let point: Vec<f64> = ctx
        .parameters::<StationFilters>()
        .near
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    let [lng, lat, _] = point[..] else {
        return Ok(HashMap::new());
    };
    let select = Query::<Station>::new()
        .filter(Station::id().in_(ids))
        .select((Station::id(), Station::position().distance_to(lng, lat)));
    let rows = ctx.db.rows(&select).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, metres)| Some((id, (metres? / 1000.0).trunc() as i64)))
        .collect())
}

/// What can be written on a station: every column, as the model says it
/// (`code` unique, `status` and `platforms` with the database's
/// defaults, the photo an upload), and what the model does not say.
#[zeste::input(model = Station, fields = all)]
pub struct StationIn {
    #[input(validate = upper_case)]
    pub code: _,
    #[input(choices("open", "closed"))]
    pub status: _,
    #[input(min = 0, max = 50)]
    pub platforms: _,
}

fn upper_case(code: &str) -> Result<(), String> {
    if code.chars().any(char::is_lowercase) {
        return Err("Use upper case.".to_owned());
    }
    Ok(())
}
