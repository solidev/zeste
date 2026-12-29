//! The stations resource: its rules, its actions, its deletion.

use zeste::api::delete::{Consequences, SafeDelete, safe_delete};
use zeste::api::resource::{self, Deleted, Writes};
use zeste::api::{ApiError, Ctx, QueryParams};
use zeste::db::geo::{Feature, FeatureCollection};
use zeste::prelude::*;
use zeste::{Resource, actions};

use super::parameters::shown;
use super::{Nearest, StationFilters, StationIn, StationOut, StationParams, StationXlsx};
use crate::models::{Station, StationId};
use crate::regions::RegionResource;

/// Everyone reads the stations; the staff writes them. A deletion is only
/// tried, and says what it would take with it, unless the request says
/// `doit=really`.
#[derive(Resource)]
#[resource(
    model = Station,
    path = "stations",
    out = StationOut,
    query = shown(ctx),
    filters = StationFilters,
    input = StationIn,
    parameters(StationParams, SafeDelete),
    delete(answer = Consequences),
    hooks,
    actions,
    exports(StationXlsx),
    nested(name = "in_region", under = RegionResource, by = region_id)
)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve, by_code, nearest, geojson))]
#[search(Station::name(), unaccent)]
#[search(Station::code(), starts_with)]
#[ordering(by(id, name, code, platforms), default("name"))]
pub struct StationResource;

#[actions]
impl StationResource {
    /// A station by its code, `GET /stations/by_code/BRE`.
    #[action(GET, path = "by_code/{code}")]
    pub async fn by_code(
        ctx: &Ctx,
        #[path] code: String,
        params: &QueryParams,
    ) -> Result<StationOut, ApiError> {
        let found = Query::<Station>::new().filter(Station::code().eq(code));
        let station = ctx.db.first(&found).await?.ok_or(ApiError::NotFound)?;
        resource::serialize_one::<StationResource>(ctx, (), station, params).await
    }

    /// The station nearest to a point, `GET /stations/nearest?lng=-4.5&lat=48.4`.
    #[action(GET)]
    pub async fn nearest(
        ctx: &Ctx,
        #[query] lng: f64,
        #[query] lat: f64,
    ) -> Result<Nearest, ApiError> {
        let metres = || Station::position().distance_to(lng, lat);
        let query = Query::<Station>::new()
            .filter(Station::position().is_not_null())
            .order_by([metres().asc()])
            .limit(1)
            .select((Station::id(), Station::name(), metres()));
        let rows = ctx.db.rows(&query).await?;
        let (station, name, metres) = rows.into_iter().next().ok_or(ApiError::NotFound)?;
        Ok(Nearest {
            station,
            name,
            distance: metres.filter(|metres| *metres > 0.0),
        })
    }

    // ANCHOR: geojson
    /// The list as a map's layer: the same filters, search and ordering.
    #[action(GET)]
    pub async fn geojson(ctx: &Ctx, params: &QueryParams) -> Result<FeatureCollection, ApiError> {
        let query = resource::list_query::<StationResource>(ctx, (), params)?;
        let query = query.select((Station::id(), Station::position()));
        let rows = ctx.db.rows(&query).await?;
        let features = rows.into_iter().map(|(id, at)| Feature::new(id, at));
        Ok(FeatureCollection::new(features.collect()))
    }
    // ANCHOR_END: geojson
}

// ANCHOR: deleting
impl Writes for StationResource {
    async fn deleting(ctx: &Ctx, id: StationId) -> Result<Deleted<Consequences>, ApiError> {
        safe_delete::<StationResource>(ctx, id).await
    }
}
// ANCHOR_END: deleting
