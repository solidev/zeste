//! The railway's figures: a view, which no model has alone.

// ANCHOR: view
use booking_models::{Reservation, ReservationStatus};
use network_models::StationId;
use timetable_models::{Journey, journey_status};
use zeste::api::{ApiError, Ctx};
use zeste::prelude::*;
use zeste::{View, actions};

/// The railway's figures, for the controllers' dashboard.
///
/// The journeys by status, the seats booked, a station's traffic. The
/// staff reads and refreshes them; a signed-in user reads them.
#[derive(View)]
#[view(path = "dashboard")]
#[rule(staff)]
#[rule(authenticated, actions(figures, station))]
pub struct Dashboard;

/// The journeys by status, and the reservations booked.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Figures {
    pub planned: i64,
    pub running: i64,
    pub arrived: i64,
    pub cancelled: i64,
    /// Reservations booked, not cancelled.
    pub booked: i64,
}

/// What a station sees go: its departures and its arrivals.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Traffic {
    pub station: StationId,
    pub departures: i64,
    pub arrivals: i64,
}

/// What a refresh did.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Refreshed {
    /// The journeys it marked `arrived`.
    pub arrived: u64,
}

#[actions]
impl Dashboard {
    /// The journeys by status, and the reservations booked.
    #[action(GET, path = "", cached(Journey, Reservation))]
    pub async fn figures(ctx: &Ctx) -> Result<Figures, ApiError> {
        let journeys =
            |status: &'static str| Query::<Journey>::new().filter(Journey::status().eq(status));
        let booked =
            Query::<Reservation>::new().filter(Reservation::status().eq(ReservationStatus::Booked));
        Ok(Figures {
            planned: ctx.db.count(&journeys(journey_status::PLANNED)).await?,
            running: ctx.db.count(&journeys(journey_status::RUNNING)).await?,
            arrived: ctx.db.count(&journeys(journey_status::ARRIVED)).await?,
            cancelled: ctx.db.count(&journeys(journey_status::CANCELLED)).await?,
            booked: ctx.db.count(&booked).await?,
        })
    }

    /// Marks now the journeys whose arrival time has passed, as the jobs do
    /// every minute.
    #[action(POST, path = "")]
    pub async fn refresh(ctx: &Ctx) -> Result<Refreshed, ApiError> {
        let arrived = Journey::mark_arrived(&ctx.db).await?;
        Ok(Refreshed { arrived })
    }

    /// A station's departures and arrivals.
    #[action(GET, path = "stations/{station}", cached(Journey))]
    pub async fn station(ctx: &Ctx, #[path] station: StationId) -> Result<Traffic, ApiError> {
        let departures = Query::<Journey>::new().filter(Journey::origin_id().eq(station));
        let arrivals = Query::<Journey>::new().filter(Journey::destination_id().eq(station));
        Ok(Traffic {
            station,
            departures: ctx.db.count(&departures).await?,
            arrivals: ctx.db.count(&arrivals).await?,
        })
    }
}
// ANCHOR_END: view
