//! Each answer of the tests' client held to the application's OpenAPI
//! document: the schema its operation gives for its status.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;
use zeste_api::{AppState, OpenApi};
use zeste_db::locks::Held as _;

use super::client::Response;

/// The validators of one document, made once per operation and status.
#[derive(Default)]
pub(crate) struct Checker {
    /// The application's documents: the state's, built once there, read
    /// where they are (not copied).
    openapi: OnceLock<Option<OpenApi>>,
    validators: Mutex<HashMap<(String, String, String), Arc<jsonschema::Validator>>>,
}

impl Checker {
    fn openapi(&self, state: &AppState) -> Option<&OpenApi> {
        let own = || state.services.get::<OpenApi>().cloned();
        self.openapi.get_or_init(own).as_ref()
    }

    fn document(&self, state: &AppState) -> &Value {
        static NONE: Value = Value::Null;
        match self.openapi(state) {
            Some(openapi) => openapi.documents().full(),
            None => &NONE,
        }
    }

    /// The path of the document (`/links/{id}`) a request's `path` is of:
    /// the one with the most segments written out.
    pub(crate) fn described_path(&self, state: &AppState, path: &str) -> Option<String> {
        let paths = self.document(state)["paths"].as_object()?;
        let given: Vec<&str> = path.split('/').collect();
        let named = |part: &str| part.starts_with('{') && part.ends_with('}');
        paths
            .keys()
            .filter(|key| {
                let parts: Vec<&str> = key.split('/').collect();
                parts.len() == given.len()
                    && (parts.iter().zip(&given)).all(|(p, g)| p == g || named(p) && !g.is_empty())
            })
            .min_by_key(|key| key.split('/').filter(|part| named(part)).count())
            .cloned()
    }

    /// The problems of `response` to a request of the route `template`
    /// (`/stations/{id}`), when the document describes its operation.
    pub(crate) fn check(
        &self,
        state: &AppState,
        template: Option<&str>,
        response: &Response,
        wrote: &[&str],
    ) -> Result<(), Vec<String>> {
        // A path no route serves (a 404 of zeste's own): nothing described.
        let Some(template) = template else {
            return Ok(());
        };
        if let Some(openapi) = self.openapi(state) {
            let untold = (openapi.documents()).untold(template, &response_method(response), wrote);
            if !untold.is_empty() {
                return Err(untold);
            }
        }
        let document = self.document(state);
        let method = response_method(response);
        let Some(operation) = document["paths"][template].get(&method) else {
            // A plugin's route the document does not describe (`/metrics`).
            return Ok(());
        };
        // What any request may be answered, whatever its operation: not
        // modified (a GET that sent the `ETag` it has), a body too large,
        // too many requests, the server's own trouble. The document does
        // not list them per operation.
        if matches!(response.status(), 304 | 413 | 429 | 500..=599) {
            return Ok(());
        }
        let (key, described) = described(operation, template, &method, response.status())?;
        let Some(schema) = json_schema(described, response)? else {
            return Ok(());
        };
        let instance: Value = serde_json::from_slice(response.bytes())
            .map_err(|e| vec![format!("the answer is not JSON: {e}")])?;
        let validator = self.validator(document, (template, &method, &key), schema)?;
        let problems: Vec<String> = validator
            .iter_errors(&instance)
            .take(10)
            .map(|error| {
                let at = error.instance_path().to_string();
                match at.is_empty() {
                    true => format!("{error}"),
                    false => format!("at {at}: {error}"),
                }
            })
            .collect();
        match problems.is_empty() {
            true => Ok(()),
            false => Err(problems),
        }
    }

    fn validator(
        &self,
        document: &Value,
        (template, method, key): (&str, &str, &str),
        schema: &Value,
    ) -> Result<Arc<jsonschema::Validator>, Vec<String>> {
        let id = (template.to_owned(), method.to_owned(), key.to_owned());
        if let Some(validator) = self.validators.held().get(&id) {
            return Ok(validator.clone());
        }
        // The operation's schema, with the document's components for its
        // references (`#/components/schemas/StationOut`).
        let mut root = match schema {
            Value::Object(map) => map.clone(),
            other => {
                let mut map = serde_json::Map::new();
                map.insert("allOf".to_owned(), Value::Array(vec![other.clone()]));
                map
            }
        };
        root.insert("components".to_owned(), document["components"].clone());
        let validator = jsonschema::draft202012::new(&Value::Object(root))
            .map(Arc::new)
            .map_err(|e| vec![format!("the document's schema cannot be read: {e}")])?;
        self.validators.held().insert(id, validator.clone());
        Ok(validator)
    }
}

fn response_method(response: &Response) -> String {
    response.method().to_ascii_lowercase()
}

/// The response `operation` describes for `status`: under the status
/// itself, its class (`4XX`) or `default`, the first found; with the key
/// it is under, which names its validator.
fn described<'d>(
    operation: &'d Value,
    template: &str,
    method: &str,
    status: u16,
) -> Result<(String, &'d Value), Vec<String>> {
    let status = status.to_string();
    let responses = &operation["responses"];
    let class = format!("{}XX", &status[..1]);
    let Some((key, described)) = [status.as_str(), class.as_str(), "default"]
        .into_iter()
        .find_map(|key| Some((key, responses.get(key)?)))
    else {
        let listed: Vec<&String> = responses
            .as_object()
            .map(|r| r.keys().collect())
            .unwrap_or_default();
        return Err(vec![format!(
            "the document does not say that {} {template} answers {status} (it says {})",
            method.to_ascii_uppercase(),
            listed
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )]);
    };
    Ok((key.to_owned(), described))
}

/// The schema `described` gives the answer's body, once the body is there
/// as described and its media type one the document lists; `None` when
/// there is nothing to validate: no body described (and none sent), no
/// schema, a body that is not JSON.
fn json_schema<'d>(
    described: &'d Value,
    response: &Response,
) -> Result<Option<&'d Value>, Vec<String>> {
    let status = response.status();
    let content = described.get("content").and_then(Value::as_object);
    let body = response.bytes();
    let Some(content) = content else {
        return match body.is_empty() {
            true => Ok(None),
            false => Err(vec![format!(
                "the document describes no body for {status}, and the answer has one"
            )]),
        };
    };
    if body.is_empty() {
        return Err(vec![format!(
            "the answer has no body, and the document describes one ({})",
            content.keys().cloned().collect::<Vec<_>>().join(", ")
        )]);
    }
    let sent = response
        .header("content-type")
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_owned();
    let bare = |media: &str| media.split(';').next().unwrap_or("").trim().to_owned();
    // A range (`image/*`, `*/*`) covers the types it names.
    let covers = |media: &str| {
        let media = bare(media);
        media == sent
            || media == "*/*"
            || media
                .strip_suffix("/*")
                .is_some_and(|kind| sent.split('/').next() == Some(kind))
    };
    let Some(media) = content
        .iter()
        .find(|(media, _)| covers(media))
        .map(|(_, described)| described)
    else {
        return Err(vec![format!(
            "the answer is {sent:?}, and the document says {}",
            content.keys().cloned().collect::<Vec<_>>().join(", ")
        )]);
    };
    let Some(schema) = media.get("schema") else {
        return Ok(None);
    };
    if !sent.ends_with("json") {
        return Ok(None);
    }
    Ok(Some(schema))
}
