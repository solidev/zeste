//! Actions answering such types, described in the OpenAPI document.

use std::collections::HashMap;

use serde_json::json;
use zeste::api::{ApiError, Ctx};
use zeste::prelude::*;
use zeste::{Resource, Serializer, actions};

use super::{Envelope, Geocoded, Geolocated, Same, Sent, Untagged};

#[derive(Debug, Clone, Model)]
#[model(table = "schema_spot")]
pub struct Spot {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Spot)]
pub struct SpotOut {
    #[field(mandatory)]
    pub id: Option<i64>,
}

#[derive(Resource)]
#[resource(model = Spot, path = "spots", out = SpotOut, query = Query::new(), actions)]
#[rule(anyone)]
pub struct SpotResource;

#[actions]
impl SpotResource {
    /// One.
    #[action(GET)]
    pub async fn one(_ctx: &Ctx) -> Result<Geolocated, ApiError> {
        Err(ApiError::NotFound)
    }

    /// A list.
    #[action(GET)]
    pub async fn many(_ctx: &Ctx) -> Result<Vec<Geocoded>, ApiError> {
        Ok(Vec::new())
    }

    /// Maybe one.
    #[action(GET)]
    pub async fn maybe(_ctx: &Ctx) -> Result<Option<Untagged>, ApiError> {
        Ok(None)
    }

    /// By name.
    #[action(GET)]
    pub async fn by_name(_ctx: &Ctx) -> Result<HashMap<String, Geocoded>, ApiError> {
        Ok(HashMap::new())
    }

    /// In an envelope.
    #[action(GET)]
    pub async fn wrapped(_ctx: &Ctx) -> Result<Envelope<SpotOut>, ApiError> {
        Err(ApiError::NotFound)
    }

    /// Reads a body.
    #[action(POST)]
    pub async fn send(_ctx: &Ctx, #[body] _body: Sent) -> Result<Same, ApiError> {
        Err(ApiError::NotFound)
    }

    /// Reads a body, maybe.
    #[action(POST)]
    pub async fn maybe_send(_ctx: &Ctx, #[body] _body: Option<Same>) -> Result<(), ApiError> {
        Ok(())
    }

    /// Any JSON, said so.
    #[action(POST)]
    pub async fn echo(
        _ctx: &Ctx,
        #[body] body: zeste::api::AnyJson,
    ) -> Result<zeste::api::AnyJson, ApiError> {
        Ok(body)
    }

    /// Its type written with `Self`.
    #[action(GET)]
    pub async fn myself(_ctx: &Ctx) -> Result<Option<Box<Self>>, ApiError> {
        Ok(None)
    }
}

impl zeste::api::openapi::JsonSchema for SpotResource {
    fn schema(_: &mut zeste::api::openapi::Components) -> serde_json::Value {
        json!({ "type": "string" })
    }
}

impl serde::Serialize for SpotResource {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str("spot")
    }
}

#[test]
fn action_bodies_are_described() {
    let app = zeste::Application::new("schemas", "1")
        .api(zeste::api::Api::new("spots").resource::<SpotResource>());
    let document = app.openapi();
    let body =
        |name: &str| document["paths"][format!("/spots/{name}")]["post"]["requestBody"].clone();
    let reference = |name: &str| json!({ "$ref": format!("#/components/schemas/{name}") });
    assert_eq!(
        body("send"),
        json!({ "required": true, "content": { "application/json": { "schema": reference("SentRequest") } } })
    );
    assert_eq!(
        body("maybe_send"),
        json!({ "required": false, "content": { "application/json": {
                "schema": { "anyOf": [reference("Same"), { "type": "null" }] } } } })
    );
    assert_eq!(
        body("echo")["content"]["application/json"]["schema"],
        json!({ "description": "Any JSON." })
    );
    assert_eq!(
        document["paths"]["/spots/myself"]["get"]["responses"]["200"]["content"]["application/json"]
            ["schema"],
        json!({ "type": ["string", "null"] })
    );
}

#[test]
fn actions_answering_derived_types_are_described() {
    let app = zeste::Application::new("schemas", "1")
        .api(zeste::api::Api::new("spots").resource::<SpotResource>());
    let document = app.openapi();
    let answer = |name: &str| {
        document["paths"][format!("/spots/{name}")]["get"]["responses"]["200"]["content"]
                ["application/json"]["schema"]
                .clone()
    };
    let reference = |name: &str| json!({ "$ref": format!("#/components/schemas/{name}") });
    assert_eq!(answer("one"), reference("Geolocated"));
    assert_eq!(
        answer("many"),
        json!({ "type": "array", "items": reference("Geocoded") })
    );
    assert_eq!(
        answer("maybe"),
        json!({ "anyOf": [reference("Untagged"), { "type": "null" }] })
    );
    assert_eq!(
        answer("by_name"),
        json!({ "type": "object", "additionalProperties": reference("Geocoded") })
    );
    assert_eq!(answer("wrapped"), reference("Envelope_for_SpotOut"));
    let schemas = &document["components"]["schemas"];
    assert_eq!(
        schemas["Envelope_for_SpotOut"]["properties"]["data"],
        reference("SpotOut")
    );
    assert_eq!(
        schemas["Geolocated"]["description"],
        "What `geolocate` answers."
    );
}
