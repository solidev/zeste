//! The stations resource.

use network_models::{Region, Station, StationId};
use timetable_models::StationDepartures as _;
use zeste::api::delete::{self, Consequences};
use zeste::api::resource::{Deleted, Writes, write_error};
use zeste::api::{ApiError, Ctx, QueryParams};
use zeste::db::geo::{Feature, FeatureCollection};
use zeste::prelude::*;
use zeste::{ParamValue, Parameters, Resource, actions};

use super::exports::{StationShortXlsx, StationXlsx};
use super::filters::StationFilters;
use super::serializers::{StationIn, StationOut};

/// Everyone can read the stations, signed in or not; the railway's staff
/// writes them. Deleting a station is only tried, and answered with what it
/// would delete, unless the request says `confirm=yes`.
#[derive(Resource)]
#[resource(
    model = Station,
    path = "stations",
    out = StationOut,
    filters = StationFilters,
    input = StationIn,
    delete(answer = Consequences),
    hooks,
    actions,
    exports(StationXlsx, StationShortXlsx),
    parameters(StationDelete),
    // The stations of a region, `/regions/{region}/stations`: a form
    // named for the notes to go under it.
    nested(name = "in_region", under = crate::regions::RegionResource, by = region_id)
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(
    anyone,
    actions(list, retrieve, count, clock, geojson, by_code, similar)
)]
#[search(Station::name(), unaccent)]
#[search(Station::code(), starts_with)]
// Its region's name, or any region's above it: the stations of the
// regions named so and of every region below them.
#[search(tree(Station::region_id(), Region::name()), unaccent)]
#[ordering(
    by(
        id,
        name,
        code,
        platforms,
        departures = Station::departures().count(),
        facilities__bike_places = Station::facilities().bike_places(),
    ),
    default("name")
)]
// Two `#[search(.., unaccent)]`: clippy takes the repeated `unaccent` for a
// duplicated attribute.
#[allow(clippy::duplicated_attributes)]
pub struct StationResource;

#[actions]
impl StationResource {
    /// How many stations there are.
    ///
    /// `cached`: it reads only the stations' table, so the cache keeps it
    /// as it keeps the list, and a write to a station makes it stale.
    #[action(GET, cached)]
    pub async fn count(ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(ctx.db.count(&Query::<Station>::new()).await?)
    }

    /// How many stations its city has, itself included.
    ///
    /// `count` on one station: a list action and an object action may share a name
    /// (`/stations/count`, `/stations/{id}/count`): the request's id says
    /// which runs, and a rule naming `count` allows both.
    #[action(GET, cached, name = "count")]
    pub async fn city_count(ctx: &Ctx, station: Station) -> Result<i64, ApiError> {
        let query = Query::<Station>::new().filter(Station::city().eq(station.city));
        Ok(ctx.db.count(&query).await?)
    }

    /// The stations as a map's layer: a GeoJSON `FeatureCollection`, the
    /// rows the list would show (its filters, its search, its ordering),
    /// every one, a station without a position with a `null` geometry.
    #[action(GET, cached)]
    pub async fn geojson(ctx: &Ctx, params: &QueryParams) -> Result<FeatureCollection, ApiError> {
        let query = zeste::api::resource::list_query::<StationResource>(ctx, (), params)?;
        let query = query.select((
            Station::id(),
            Station::name(),
            Station::status(),
            Station::position(),
        ));
        let rows = ctx.db.rows(&query).await?;
        Ok(FeatureCollection::new(
            rows.into_iter()
                .map(|(id, name, status, position)| {
                    Feature::new(id, position)
                        .with("name", name)
                        .with("status", status)
                })
                .collect(),
        ))
    }

    // ANCHOR: by_code
    /// A station by its code (`PAR`), as a retrieve answers it: the code
    /// is a segment of the path, `/stations/by_code/PAR`.
    #[action(GET, path = "by_code/{code}", cached)]
    pub async fn by_code(
        ctx: &Ctx,
        #[path] code: String,
        params: &QueryParams,
    ) -> Result<StationOut, ApiError> {
        let found = Query::<Station>::new().filter(Station::code().eq(code));
        let station = ctx.db.first(&found).await?.ok_or(ApiError::NotFound)?;
        zeste::api::resource::serialize_one::<StationResource>(ctx, (), station, params).await
    }
    // ANCHOR_END: by_code

    /// The names closest to a name, misspelt or not, closest first.
    ///
    /// By trigram similarity (`pg_trgm`, zeste's feature `trigram`),
    /// Django's `TrigramSimilarity`. At most five, each at least 0.3
    /// alike.
    #[action(GET)]
    pub async fn similar(ctx: &Ctx, #[query] name: String) -> Result<Vec<String>, ApiError> {
        let alike = || Station::name().similarity(name.clone());
        let query = Query::<Station>::new()
            .filter(alike().gt(0.3))
            .order_by([alike().desc(), Station::name().asc()])
            .limit(5)
            .select(Station::name());
        let names: Vec<(String,)> = ctx.db.rows(&query).await?;
        Ok(names.into_iter().map(|(name,)| name).collect())
    }

    /// The server's time, in seconds.
    ///
    /// Not `cached`: it reads what the cache does not see (the clock), so
    /// its answers are never kept.
    #[action(GET)]
    pub async fn clock(_ctx: &Ctx) -> Result<u64, ApiError> {
        Ok(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| ApiError::Internal(e.to_string()))?
            .as_secs())
    }
}

/// What a deletion of a station reads.
#[derive(Debug, Parameters)]
#[parameters(read_by(StationResource), on(destroy))]
pub struct StationDelete {
    /// `yes` deletes; without it the deletion is only tried, and the
    /// answer says what it would delete.
    pub confirm: Option<Confirm>,
}

/// [`StationDelete::confirm`]'s value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ParamValue)]
pub enum Confirm {
    Yes,
}

impl Writes for StationResource {
    async fn deleting(ctx: &Ctx, id: StationId) -> Result<Deleted<Consequences>, ApiError> {
        // The station goes with what the models say depends on it, in
        // every domain: the tables are the application's.
        let deleted = delete::cascade(&ctx.db, ctx.tables(), Station::TABLE, vec![id])
            .await
            .map_err(write_error)?;
        Ok(Deleted {
            body: deleted,
            simulated: ctx.parameters::<StationDelete>().confirm != Some(Confirm::Yes),
        })
    }
}
