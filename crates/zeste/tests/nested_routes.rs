//! Nested routes (`nested(under = …, by = …)`, zeste's feature
//! `nested-routes`): each route of a form, a resource under two parents, a
//! named chain two levels deep, a child of another parent and a parent the
//! user may not see (404 at each level), the parent's key on a creation
//! and a change (absent, `null`, another: the URL's), the resource's own
//! routes kept or not (`flat = false`), actions, pagination (a cursor
//! included), filters, search, ordering and exports under a form, the
//! switches (the application's, a domain's), the OpenAPI document, the
//! trailing slash, `zeste routes`, `zeste check`, the cache, the hooks'
//! `Call::parents`, the test client's forms; on zeste's dispatcher, axum
//! and actix-web. On PostgreSQL. `ZESTE_NESTED_ROUTES` is in
//! `nested_routes_env.rs`, a process of its own.
//!
//! The models, the application and the helpers are here; the tests in
//! `nested_routes/`: `routes.rs`, `switches.rs`, `openapi.rs`, `around.rs`.
#![cfg(all(
    feature = "testing",
    feature = "nested-routes",
    feature = "axum",
    feature = "actix",
    feature = "cache"
))]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use zeste::api::{
    Api, ApiError, AppState, Around, BoxFuture, Call, Ctx, Identity, Next, QueryParams,
    TrailingSlash,
};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, FilterSet, Input, Resource, Serializer, actions};

// ------------------------------------------------------------- the models

#[derive(Debug, Clone, Model)]
#[model(table = "nest_region")]
pub struct Region {
    pub id: RegionId,
    #[column(max_length = 50)]
    pub name: String,
    pub hidden: bool,
}

/// Stations: their keys are prefixed in URLs (`st_3`).
#[derive(Debug, Clone, Model)]
#[model(table = "nest_station", prefix = "st")]
pub struct Station {
    pub id: StationId,
    #[fk(Region)]
    pub region_id: RegionId,
    #[column(max_length = 50)]
    pub name: String,
    #[column(db_default = "false")]
    pub hidden: bool,
}

#[derive(Debug, Clone, Model)]
#[model(table = "nest_note")]
pub struct Note {
    pub id: NoteId,
    #[fk(Station)]
    pub station_id: StationId,
    #[column(max_length = 200)]
    pub text: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "nest_train")]
pub struct Train {
    pub id: TrainId,
    #[column(max_length = 50)]
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "nest_wagon")]
pub struct Wagon {
    pub id: WagonId,
    #[fk(Train)]
    pub train_id: TrainId,
    pub position: i32,
}

#[derive(Debug, Clone, Model)]
#[model(table = "nest_journey")]
pub struct Journey {
    pub id: JourneyId,
    #[column(max_length = 50)]
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "nest_passenger")]
pub struct Passenger {
    pub id: PassengerId,
    #[column(max_length = 50)]
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "nest_reservation")]
pub struct Reservation {
    pub id: ReservationId,
    #[fk(Journey)]
    pub journey_id: JourneyId,
    #[fk(Passenger)]
    pub passenger_id: Option<PassengerId>,
    #[column(max_length = 10)]
    pub seat: String,
}

// ---------------------------------------------------------- the resources

/// What a user sees: staff everything, anyone else what is not hidden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seen {
    All,
    Public,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Region)]
pub struct RegionOut {
    pub id: Option<RegionId>,
    pub name: Option<String>,
}

/// The regions.
#[derive(Resource)]
#[resource(model = Region, path = "regions", out = RegionOut, mode = Seen)]
#[rule(staff, mode = Seen::All)]
#[rule(anyone, mode = Seen::Public)]
#[mode(Seen::All, query = Query::new())]
#[mode(Seen::Public, query = Query::new().filter(Region::hidden().eq(false)))]
pub struct RegionResource;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Station)]
pub struct StationOut {
    pub id: Option<StationId>,
    #[field(name = "region")]
    pub region_id: Option<RegionId>,
    pub name: Option<String>,
}

#[derive(Debug, Input)]
#[input(model = Station)]
pub struct StationIn {
    #[input(name = "region", fk)]
    pub region_id: Option<RegionId>,
    pub name: Option<String>,
}

/// The stations, and those of a region: a named form, which notes go
/// under.
#[derive(Resource)]
#[resource(model = Station, path = "stations", out = StationOut, input = StationIn, mode = Seen,
           nested(name = "in_region", under = RegionResource, by = region_id))]
#[rule(staff, mode = Seen::All)]
#[rule(anyone, mode = Seen::Public)]
#[mode(Seen::All, query = Query::new())]
#[mode(Seen::Public, query = Query::new().filter(Station::hidden().eq(false)))]
pub struct StationResource;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Note)]
pub struct NoteOut {
    pub id: Option<NoteId>,
    #[field(name = "station")]
    pub station_id: Option<StationId>,
    pub text: Option<String>,
}

#[derive(Debug, Input)]
#[input(model = Note)]
pub struct NoteIn {
    #[input(name = "station", fk)]
    pub station_id: Option<StationId>,
    #[input(max_length = 200)]
    pub text: Option<String>,
}

#[derive(Debug, Default, FilterSet)]
#[filterset(model = Note)]
pub struct NoteFilters {
    #[filter(path = Note::text())]
    pub text: Option<String>,
}

/// The notes: under a station, and under a station of a region (the
/// station checked inside its region).
#[derive(Resource)]
#[resource(model = Note, path = "notes", out = NoteOut, input = NoteIn, filters = NoteFilters,
           delete, actions,
           nested(under = StationResource, by = station_id),
           nested(under = StationResource::in_region, by = station_id))]
#[rule(anyone)]
#[ordering(by(id, text), default("id"))]
#[search(Note::text())]
pub struct NoteResource;

#[actions]
impl NoteResource {
    /// A note's text, upper case: an object's action.
    #[action(GET)]
    pub async fn shout(_ctx: &Ctx, note: Note) -> Result<String, ApiError> {
        Ok(note.text.to_uppercase())
    }

    /// How many notes the list shows: a list's action, through
    /// `list_query` (under a form, its parent's).
    #[action(GET)]
    pub async fn count(ctx: &Ctx, params: &QueryParams) -> Result<i64, ApiError> {
        let query = zeste::api::resource::list_query::<NoteResource>(ctx, (), params)?;
        Ok(ctx.db.count(&query).await?)
    }
}

/// Notes for the signed-in only: their rules answer before the station
/// is read.
#[derive(Resource)]
#[resource(model = Note, path = "private", out = NoteOut,
           nested(under = StationResource, by = station_id, flat = false))]
#[rule(authenticated)]
pub struct PrivateNotes;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Train)]
pub struct TrainOut {
    pub id: Option<TrainId>,
    pub name: Option<String>,
}

#[derive(Resource)]
#[resource(model = Train, path = "trains", out = TrainOut)]
#[rule(anyone)]
pub struct TrainResource;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Wagon)]
pub struct WagonOut {
    pub id: Option<WagonId>,
    pub position: Option<i32>,
}

#[derive(Debug, Input)]
#[input(model = Wagon)]
pub struct WagonIn {
    pub position: Option<i32>,
}

/// Wagons, only under their train: their input has no train, the
/// URL's is set on the insert.
#[derive(Resource)]
#[resource(model = Wagon, path = "wagons", out = WagonOut, input = WagonIn,
           nested(under = TrainResource, by = train_id, flat = false))]
#[rule(anyone)]
pub struct WagonResource;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Journey)]
pub struct JourneyOut {
    pub id: Option<JourneyId>,
    pub name: Option<String>,
}

#[derive(Resource)]
#[resource(model = Journey, path = "journeys", out = JourneyOut)]
#[rule(anyone)]
pub struct JourneyResource;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Passenger)]
pub struct PassengerOut {
    pub id: Option<PassengerId>,
    pub name: Option<String>,
}

#[derive(Resource)]
#[resource(model = Passenger, path = "passengers", out = PassengerOut)]
#[rule(anyone)]
pub struct PassengerResource;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Reservation)]
pub struct ReservationOut {
    pub id: Option<ReservationId>,
    #[field(name = "journey")]
    pub journey_id: Option<JourneyId>,
    #[field(name = "passenger")]
    pub passenger_id: Option<Option<PassengerId>>,
    pub seat: Option<String>,
}

#[derive(Debug, Input)]
#[input(model = Reservation)]
pub struct ReservationIn {
    #[input(name = "journey", fk)]
    pub journey_id: Option<JourneyId>,
    #[input(name = "passenger", fk)]
    pub passenger_id: Option<Option<PassengerId>>,
    #[input(max_length = 10)]
    pub seat: Option<String>,
}

/// Reservations: under a journey, and under a passenger. A cursor.
#[derive(Resource)]
#[resource(model = Reservation, path = "reservations", out = ReservationOut,
           input = ReservationIn, pagination = cursor, page_size = 2,
           nested(under = JourneyResource, by = journey_id),
           nested(under = PassengerResource, by = passenger_id))]
#[rule(anyone)]
#[ordering(by(id, seat), default("id"))]
pub struct ReservationResource;

// -------------------------------------------------------- the application

fn app() -> Application {
    Application::new("Nested", "1")
        .with(zeste::api::export::Csv::new())
        .with(zeste::cache::Cache::memory().resource::<NoteResource>(Duration::from_secs(60)))
        .api(
            Api::new("network")
                .resource::<RegionResource>()
                .resource::<StationResource>()
                .resource::<NoteResource>()
                .resource::<PrivateNotes>(),
        )
        .api(
            Api::new("fleet")
                .resource::<TrainResource>()
                .resource::<WagonResource>(),
        )
        .api(
            Api::new("booking")
                .resource::<JourneyResource>()
                .resource::<PassengerResource>()
                .resource::<ReservationResource>(),
        )
}

const TABLES: &str = "
    INSERT INTO nest_region (id, name, hidden) VALUES (1, 'Bretagne', false), (2, 'Secret', true);
    INSERT INTO nest_station (id, region_id, name, hidden) VALUES
        (1, 1, 'Brest', false), (2, 1, 'Quimper', false), (3, 2, 'Bunker', false),
        (4, 1, 'Closed', true);
    INSERT INTO nest_note (id, station_id, text) VALUES
        (1, 1, 'windy'), (2, 1, 'rainy'), (3, 2, 'sunny'), (4, 3, 'dark'), (5, 4, 'shut');
    INSERT INTO nest_train (id, name) VALUES (1, 'TER'), (2, 'TGV');
    INSERT INTO nest_wagon (id, train_id, position) VALUES (1, 1, 1), (2, 1, 2), (3, 2, 1);
    INSERT INTO nest_journey (id, name) VALUES (1, 'morning'), (2, 'evening');
    INSERT INTO nest_passenger (id, name) VALUES (1, 'Alice'), (2, 'Bob');
    INSERT INTO nest_reservation (id, journey_id, passenger_id, seat) VALUES
        (1, 1, 1, '1A'), (2, 1, 2, '1B'), (3, 1, NULL, '1C'), (4, 2, 1, '2A'), (5, 1, 1, '1D');
    SELECT setval(pg_get_serial_sequence('nest_note', 'id'), 100);
    SELECT setval(pg_get_serial_sequence('nest_wagon', 'id'), 100);
    SELECT setval(pg_get_serial_sequence('nest_reservation', 'id'), 100);
";

async fn database(app: &Application, schema: &str) -> Option<Db> {
    let db = zeste::testing::fresh_schema(app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Region>(),
        zeste::schema::Table::of::<Station>(),
        zeste::schema::Table::of::<Note>(),
        zeste::schema::Table::of::<Train>(),
        zeste::schema::Table::of::<Wagon>(),
        zeste::schema::Table::of::<Journey>(),
        zeste::schema::Table::of::<Passenger>(),
        zeste::schema::Table::of::<Reservation>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(TABLES).await.unwrap();
    Some(db)
}

fn staff() -> Identity {
    Identity {
        id: 1.into(),
        is_staff: true,
        ..Default::default()
    }
}

/// The ids of a list's answer.
fn ids(answer: &Value) -> Vec<i64> {
    answer["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_i64().unwrap())
        .collect()
}

#[path = "nested_routes/routes.rs"]
mod routes;

#[path = "nested_routes/switches.rs"]
mod switches;

#[path = "nested_routes/openapi.rs"]
mod openapi;

#[path = "nested_routes/around.rs"]
mod around;
