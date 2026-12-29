//! What goes out of a station, and what can be written.

use std::collections::HashMap;

use jiff::civil::Date;
use zeste::Input;
use zeste::api::{ApiError, Ctx};
use zeste::prelude::*;

use super::StationParams;
use crate::models::{RegionId, Station, StationId};
use crate::regions::RegionOut;

/// A station as another object shows it.
#[zeste::serializer(model = Station, fields(id, code, name), mandatory(id))]
pub struct StationBrief;

/// A station as it goes out: its columns, and what is asked for.
#[zeste::serializer(
    model = Station,
    fields = all,
    mandatory(id, code, name),
    parameters(StationParams)
)]
pub struct StationOut {
    #[nested(key = region_id, on_request)]
    pub region_details: Option<RegionOut>,
    /// How many journeys leave from it.
    #[annotated(expr = Station::departures().count(), on_request)]
    pub departures: Option<i64>,
    /// How far it is from the point `near` gives, in metres; absent
    /// without `near`.
    #[computed(loader = distances, key = id, optional, reads())]
    pub distance: Option<f64>,
}

/// The distances to `near`, for the page.
async fn distances(ctx: &Ctx, ids: Vec<StationId>) -> Result<HashMap<StationId, f64>, ApiError> {
    let near = &ctx.parameters::<StationParams>().near;
    let Some([lng, lat]) = near.as_deref() else {
        return Ok(HashMap::new());
    };
    let query = Query::<Station>::new()
        .filter(Station::id().in_(ids))
        .select((Station::id(), Station::position().distance_to(*lng, *lat)));
    let rows = ctx.db.rows(&query).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, metres)| Some((id, metres?)))
        .collect())
}

// ANCHOR: input
/// What can be written of a station.
#[derive(Debug, Input)]
#[input(model = Station, unique(code))]
pub struct StationIn {
    #[input(max_length = 8, validate = upper_case)]
    pub code: Option<String>,
    #[input(max_length = 200)]
    pub name: Option<String>,
    #[input(max_length = 100)]
    pub city: Option<String>,
    #[input(choices("open", "closed"), default = "open")]
    pub status: Option<String>,
    #[input(min = 0, max = 50, default = 0)]
    pub platforms: Option<i32>,
    pub opened: Option<Option<Date>>,
    #[input(name = "region", fk)]
    pub region_id: Option<RegionId>,
}

fn upper_case(code: &str) -> Result<(), String> {
    match code.chars().any(char::is_lowercase) {
        true => Err("Use upper case.".to_owned()),
        false => Ok(()),
    }
}
// ANCHOR_END: input
