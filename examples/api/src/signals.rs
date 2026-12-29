//! What the signalling system tells the railway: endpoints.

use serde_json::json;
use zeste::api::openapi::AnyJson;
use zeste::api::{ApiError, Ctx};
use zeste::endpoint;
use zeste::prelude::*;

use crate::models::{Journey, JourneyColumn, JourneyId};

/// A train that leaves.
#[derive(Debug, serde::Deserialize, zeste::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Departure {
    /// The journey's code.
    pub journey: String,
}

/// The journey, on its way.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Departed {
    pub journey: JourneyId,
}

// ANCHOR: endpoint
/// The signalling system calls this when a train leaves. Never throttled:
/// a train does not wait.
// ANCHOR: throttle
#[endpoint(POST, path = "signals/departed", rule(staff), throttle(none))]
// ANCHOR_END: throttle
pub async fn departed(ctx: &Ctx, #[body] departure: Departure) -> Result<Departed, ApiError> {
    let found = Query::<Journey>::new().filter(Journey::code().eq(departure.journey));
    let mut journey = ctx.db.first(&found).await?.ok_or(ApiError::NotFound)?;
    journey.departed = true;
    journey.update(&ctx.db, &[JourneyColumn::Departed]).await?;
    Ok(Departed {
        journey: journey.id,
    })
}
// ANCHOR_END: endpoint

// ANCHOR: any-json
/// Any other signal, whose shape is the signalling system's: acknowledged
/// by its kind.
#[endpoint(POST, path = "signals/other", rule(staff))]
pub async fn other(_ctx: &Ctx, #[body] signal: AnyJson) -> Result<AnyJson, ApiError> {
    let kind = signal["kind"].as_str().unwrap_or("unknown");
    Ok(AnyJson(json!({ "received": kind })))
}
// ANCHOR_END: any-json
