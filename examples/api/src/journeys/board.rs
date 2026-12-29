//! The departures board, `/board`: a serializer written by hand, for an
//! output that is not the model's columns.

use std::collections::HashMap;

use serde_json::{Value, json};
use zeste::Resource;
use zeste::api::fields::{FieldDef, FieldSet, NestedDef, Nests, nested_key};
use zeste::api::openapi::Components;
use zeste::api::{ApiError, Ctx, Serializer};
use zeste::prelude::*;

use crate::models::{Journey, Station, StationId};
use crate::stations::StationBrief;

/// A line of the board: `08:05 J100, Brest`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BoardOut {
    pub time: String,
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination_details: Option<StationBrief>,
}

/// Always sent.
const fn always(name: &'static str) -> FieldDef {
    let mut field = FieldDef::new(name);
    field.mandatory = true;
    field
}

/// The destination: a station's brief.
const DESTINATION: FieldDef = {
    let mut field = FieldDef::new("destination_details");
    field.nested = Some(NestedDef::new(|| StationBrief::FIELDS));
    field
};

// ANCHOR: nests
impl Nests<{ nested_key("destination_details") }> for BoardOut {
    type Child = StationBrief;
}
// ANCHOR_END: nests

impl Serializer for BoardOut {
    type Model = Journey;
    /// The destinations of the page.
    type Loaded = HashMap<StationId, StationBrief>;

    const FIELDS: &'static [FieldDef] = &[always("time"), always("code"), DESTINATION];

    fn schema(components: &mut Components) -> Value {
        json!({
            "type": "object",
            "properties": {
                "time": { "type": "string" },
                "code": { "type": "string" },
                "destination_details": StationBrief::schema(components),
            },
            "required": ["time", "code"],
        })
    }

    fn tables() -> Vec<&'static str> {
        vec![Journey::TABLE, Station::TABLE]
    }

    async fn load(
        ctx: &Ctx,
        rows: &[Journey],
        fields: &FieldSet,
    ) -> Result<Self::Loaded, ApiError> {
        if !fields.has("destination_details") {
            return Ok(HashMap::new());
        }
        let ids = rows.iter().map(|journey| journey.destination_id);
        let query = Query::<Station>::new().filter(Station::id().in_(ids));
        let stations = ctx.db.all(&query).await?;
        let child = fields.child("destination_details", ctx.user.as_ref(), &ctx.params);
        let mut loaded = StationBrief::load(ctx, &stations, &child).await?;
        Ok(stations
            .into_iter()
            .map(|station| {
                let id = station.id;
                (id, StationBrief::build(station, &mut loaded, &child))
            })
            .collect())
    }

    fn build(row: Journey, loaded: &mut Self::Loaded, _fields: &FieldSet) -> Self {
        let paris = row
            .departs_at
            .to_zoned_datetime(jiff::tz::get!("Europe/Paris"));
        BoardOut {
            time: paris.strftime("%H:%M").to_string(),
            code: row.code,
            destination_details: loaded.get(&row.destination_id).cloned(),
        }
    }
}

/// The journeys still to leave, the next first. A signed-in user reads it
/// and the dashboard within one budget.
#[derive(Resource)]
#[resource(
    model = Journey,
    path = "board",
    out = BoardOut,
    query = Query::new().filter(Journey::departed().eq(false)),
    // ANCHOR: throttle
    throttle(scope = "figures", user = "60/minute")
    // ANCHOR_END: throttle
)]
#[rule(anyone, actions(list))]
#[ordering(by(departs_at), default("departs_at"))]
pub struct BoardResource;
