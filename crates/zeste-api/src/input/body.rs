//! An action's `#[body]`: the request's JSON read as its type, a value
//! that does not read answered as an input's is (DRF's message at the
//! field, by its path), never with serde's English sentence.

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::openapi::{JsonSchema, Mistakes};
use crate::{ApiError, FieldErrors, Msg};

/// `body` read as a `T`; a mistake is a 400 at the field it is in, or on
/// the whole body. What its type's limits refuse (`#[schema(max_length =
/// 254)]`) is said with it, each at its place.
pub fn body_as<T: DeserializeOwned + JsonSchema>(body: &Value) -> Result<T, ApiError> {
    let mut errors = FieldErrors::new();
    let whole = Mistakes::of::<T>(body).add_to(&mut errors, None);
    match crate::dates::strict::located::<T>(body) {
        Ok(read) => match whole {
            Some(message) => Err(ApiError::BadRequest(message)),
            None if errors.is_empty() => Ok(read),
            None => Err(ApiError::Validation(errors)),
        },
        Err(error) => Err(unread(body, &error, errors)),
    }
}

/// What is answered of a body that is not its type, with the `errors` its
/// limits found.
fn unread(
    body: &Value,
    error: &serde_path_to_error::Error<serde_json::Error>,
    mut errors: FieldErrors,
) -> ApiError {
    match super::located::located(error) {
        Some((path, message)) if !path.is_empty() => {
            errors.add_at(&path, message);
            ApiError::Validation(errors)
        }
        _ if let Some(date) = crate::dates::refused(&error.inner().to_string()) => {
            ApiError::BadRequest(date.into())
        }
        _ if let Some(said) = super::located::for_the_client(&error.inner().to_string()) => {
            ApiError::BadRequest(said.into())
        }
        _ if !body.is_object() => ApiError::BadRequest(Msg::JsonObject.into()),
        _ => ApiError::BadRequest(Msg::Invalid.into()),
    }
}
