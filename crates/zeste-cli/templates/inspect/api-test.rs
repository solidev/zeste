//! The API, resource by resource: a request without credentials is refused;
//! a superuser lists the rows of the database the models were written from
//! (only read); each row listed is created again, through the API's JSON,
//! in a schema migrated from nothing, then changed and deleted there.
//! Written by `zeste inspect`; runs when ZESTE_INSPECT_SOURCE and
//! ZESTE_INSPECT_REBUILD are set (see tests/copy.rs: the same schema, the
//! same need of a superuser on that server).

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use zeste::api::{ApiError, Authenticate, BoxFuture, Identity};
use zeste::prelude::Db;

const SCHEMA: &str = "zeste_inspect_api";

/// Signs every request that has a bearer token in as a superuser: for this
/// test only.
struct Superuser;

impl Authenticate for Superuser {
    fn authenticate<'a>(
        &'a self,
        _: &'a Db,
        authorization: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>> {
        Box::pin(async move {
            Ok(authorization.map(|_| Identity {
                id: 1.into(),
                is_superuser: true,
                is_staff: true,
                ..Identity::default()
            }))
        })
    }
}

async fn call(
    router: &axum::Router,
    method: &str,
    uri: &str,
    signed_in: bool,
    body: Option<&Value>,
) -> (u16, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("Content-Type", "application/json");
    if signed_in {
        request = request.header("Authorization", "Bearer test");
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let response = router
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// The row without what the database gives.
fn written(row: &Value, key: &str, identity: bool, generated: &[&str]) -> Value {
    let mut row = row.clone();
    if let Some(object) = row.as_object_mut() {
        if identity {
            object.remove(key);
        }
        for column in generated {
            object.remove(*column);
        }
    }
    row
}

/// path, key, the database gives the key, generated columns.
