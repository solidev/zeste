//! What `GET /stations/nearest` answers.

use crate::models::StationId;

// ANCHOR: schema
/// The station nearest to a point.
#[derive(serde::Serialize, zeste::JsonSchema)]
pub struct Nearest {
    pub station: StationId,
    pub name: String,
    /// In metres; absent when the point is in the station.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<f64>,
}
// ANCHOR_END: schema
