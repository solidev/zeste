//! The railway's API over HTTP: the cases, independent of the web
//! framework. `api_actix.rs` and `api_axum.rs` run each of them through
//! their own [`Client`].
//!
//! The client and the helpers are here; the cases in `api_cases/`, by
//! subject, re-exported.

use serde_json::{Value, json};
use zeste::prelude::Db;

/// Sends requests to the application; each web framework has its own.
#[allow(async_fn_in_trait)]
pub trait Client {
    /// Sends a request, signed in with `token` if there is one; returns the
    /// status and the JSON body.
    async fn request(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (u16, Value);

    /// An anonymous GET.
    async fn get(&self, uri: &str) -> (u16, Value) {
        self.request("GET", uri, None, None).await
    }

    async fn get_as(&self, token: &str, uri: &str) -> (u16, Value) {
        self.request("GET", uri, Some(token), None).await
    }

    /// A POST without body.
    async fn post_as(&self, token: &str, uri: &str) -> (u16, Value) {
        self.request("POST", uri, Some(token), None).await
    }

    /// A request with a JSON body.
    async fn send_as(&self, token: &str, method: &str, uri: &str, body: Value) -> (u16, Value) {
        self.request(method, uri, Some(token), Some(body)).await
    }
}

const ROOT: &str = "root-token";
const STAFF: &str = "staff-token";
const ALICE: &str = "alice-token";
const BOB: &str = "bob-token";
const CAROL: &str = "carol-token";

fn listed(uri: &str, status: u16, body: &Value) -> Vec<i64> {
    assert_eq!(status, 200, "{uri}: {body}");
    body["results"]
        .as_array()
        .unwrap_or_else(|| panic!("{uri}: no results in {body}"))
        .iter()
        .map(|r| key_number(&r["id"]))
        .collect()
}

/// A key as a number: an integer key itself; a UUID the seed gave
/// (passenger and reservation `n`, `…10n`, `…20n`) its `n`; another UUID
/// (made since) 0.
fn key_number(id: &Value) -> i64 {
    if let Some(n) = id.as_i64() {
        return n;
    }
    let text = id.as_str().expect("id");
    match text.strip_prefix("00000000-0000-7000-8000-000000000") {
        Some(rest) => rest.parse::<i64>().map_or(0, |n| n % 100),
        None => 0,
    }
}

/// The ids of a list response, in order.
async fn ids(c: &impl Client, uri: &str) -> Vec<i64> {
    let (status, body) = c.get(uri).await;
    listed(uri, status, &body)
}

/// The ids of a list response for a signed-in user, in order.
async fn ids_as(c: &impl Client, token: &str, uri: &str) -> Vec<i64> {
    let (status, body) = c.get_as(token, uri).await;
    listed(uri, status, &body)
}

#[path = "api_cases/reading.rs"]
mod reading;
pub use reading::*;

#[path = "api_cases/filters.rs"]
mod filters;
pub use filters::*;

#[path = "api_cases/permissions.rs"]
mod permissions;
pub use permissions::*;

#[path = "api_cases/actions.rs"]
mod actions;
pub use actions::*;

#[path = "api_cases/writes.rs"]
mod writes;
pub use writes::*;

#[path = "api_cases/hooks.rs"]
mod hooks;
pub use hooks::*;

#[path = "api_cases/keys.rs"]
mod keys;
pub use keys::*;

#[path = "api_cases/endpoints.rs"]
mod endpoints;
pub use endpoints::*;

#[path = "api_cases/unpaged.rs"]
mod unpaged;
pub use unpaged::*;
