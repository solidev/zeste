//! The railway's figures: a view, which no model has alone.

use jiff::{SignedDuration, Timestamp};
use zeste::api::{ApiError, Ctx};
use zeste::prelude::*;
use zeste::{Parameters, View, actions};

use crate::models::{Delay, Journey, StationId};

/// The days the figures are counted over.
#[derive(Debug, Parameters)]
#[parameters(read_by(Dashboard))]
pub struct Period {
    /// So many days back: 1 by default.
    #[parameter(default = 1)]
    pub days: u16,
}

/// How the trains run.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Summary {
    pub journeys: i64,
    pub delays: i64,
}

/// What a station sees leave and arrive.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Traffic {
    pub departures: i64,
    pub arrivals: i64,
}

// ANCHOR: view
/// The railway's figures.
#[derive(View)]
// ANCHOR: throttle
#[view(
    path = "dashboard",
    parameters(Period),
    throttle(scope = "figures", user = "60/minute")
)]
// ANCHOR_END: throttle
#[rule(staff)]
#[rule(group("controllers"), actions(summary))]
pub struct Dashboard;

#[actions]
impl Dashboard {
    /// The journeys and the delays of the period, `GET /dashboard`.
    #[action(GET, path = "")]
    pub async fn summary(ctx: &Ctx) -> Result<Summary, ApiError> {
        let from = since(ctx);
        let journeys = Query::<Journey>::new().filter(Journey::departs_at().ge(from));
        let delays = Query::<Delay>::new().filter(Delay::reported().ge(from));
        Ok(Summary {
            journeys: ctx.db.count(&journeys).await?,
            delays: ctx.db.count(&delays).await?,
        })
    }

    /// A station's traffic, `GET /dashboard/stations/{station}`.
    #[action(GET, path = "stations/{station}")]
    pub async fn station(ctx: &Ctx, #[path] station: StationId) -> Result<Traffic, ApiError> {
        let journeys = Query::<Journey>::new().filter(Journey::departs_at().ge(since(ctx)));
        let departures = journeys.clone().filter(Journey::origin_id().eq(station));
        let arrivals = journeys.filter(Journey::destination_id().eq(station));
        Ok(Traffic {
            departures: ctx.db.count(&departures).await?,
            arrivals: ctx.db.count(&arrivals).await?,
        })
    }
}
// ANCHOR_END: view

/// The beginning of the period asked for.
fn since(ctx: &Ctx) -> Timestamp {
    let days = ctx.parameters::<Period>().days;
    Timestamp::now() - SignedDuration::from_hours(24 * i64::from(days))
}
