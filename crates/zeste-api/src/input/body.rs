//! An action's `#[body]`: the request's JSON read as its type, a value
//! that does not read answered as an input's is (DRF's message at the
//! field, by its path), never with serde's English sentence.

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{ApiError, FieldErrors, Msg};

/// `body` read as a `T`; a mistake is a 400 at the field it is in, or on
/// the whole body.
pub fn body_as<T: DeserializeOwned>(body: &Value) -> Result<T, ApiError> {
    let error = match crate::dates::strict::located::<T>(body) {
        Ok(read) => return Ok(read),
        Err(error) => error,
    };
    match super::located::located(&error) {
        Some((path, message)) if !path.is_empty() => {
            let mut errors = FieldErrors::new();
            errors.add_at(&path, message);
            Err(ApiError::Validation(errors))
        }
        _ if let Some(date) = crate::dates::refused(&error.inner().to_string()) => {
            Err(ApiError::BadRequest(date.into()))
        }
        _ if let Some(said) = super::located::for_the_client(&error.inner().to_string()) => {
            Err(ApiError::BadRequest(said.into()))
        }
        _ if !body.is_object() => Err(ApiError::BadRequest(Msg::JsonObject.into())),
        _ => Err(ApiError::BadRequest(Msg::Invalid.into())),
    }
}
