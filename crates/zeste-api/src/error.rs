//! API errors and their HTTP form. The web-framework adapters turn
//! `status()` and `body()` into a response.

mod fields;

use std::fmt;

use serde_json::{Value, json};
use zeste_query::translate::{HasLanguage, Translate};

use crate::{Message, Msg};

pub use fields::FieldErrors;

/// What a request is refused or fails with: each a status and a body, as
/// DRF answers them.
#[derive(Debug)]
pub enum ApiError {
    /// 400 with a message: one of zeste's ([`Msg`]), an
    /// application's text, or its translated message.
    BadRequest(Message),
    /// 400 with messages per field or query parameter, as DRF and
    /// django-filter answer them; a JSON field's by key and index
    /// ([`FieldErrors`]). A flat map of messages becomes one with
    /// `.into()`.
    Validation(FieldErrors),
    /// 401: no credentials, or wrong ones.
    Unauthorized,
    /// 403: signed in, but no rule allows the action.
    Forbidden,
    /// 404.
    NotFound,
    /// 405: the resource does not support this kind of request. The
    /// methods the path does answer, for the `Allow` header (none known:
    /// no header).
    MethodNotAllowed(Vec<&'static str>),
    /// 500; the cause is logged, never sent to the client.
    Database(zeste_db::Error),
    /// 500 for anything else that is the server's fault.
    Internal(String),
    /// A status and a body of the application's own: an action that
    /// answers a refusal with more than a message.
    Response(u16, Value),
}

/// A field of an input, by the name the request gives it. The `Input`
/// derive writes an enum of them (`LoanInField::Book`), which
/// [`ApiError::field`] takes: an error cannot be on a field the input
/// does not have.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a field of an input",
    label = "not a field of an input",
    note = "an input's fields are its derive's enum: `ApiError::field(LoanInField::Book, \"…\")`",
    note = "for a name known only as text, `ApiError::field_unchecked(name, \"…\")`"
)]
pub trait FieldName {
    /// The field's name, as the request gives it.
    fn field_name(&self) -> &'static str;
}

impl ApiError {
    /// A 400 on one field of an input, answered as the input's own errors
    /// are: `ApiError::field(LoanInField::Book, "This book is out.")`
    /// answers `{"book": ["This book is out."]}`.
    pub fn field(field: impl FieldName, message: impl Into<Message>) -> ApiError {
        ApiError::field_unchecked(field.field_name(), message)
    }

    /// The same on a name given as text: for code that does not know the
    /// input (a plugin told its field's name, a part of a multipart
    /// body). Nothing checks that the request has such a field.
    pub fn field_unchecked(name: impl Into<String>, message: impl Into<Message>) -> ApiError {
        let mut errors = FieldErrors::new();
        errors.add(&name.into(), message);
        ApiError::Validation(errors)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::BadRequest(msg) => write!(f, "{msg}"),
            ApiError::Validation(errors) => write!(f, "invalid parameters: {errors:?}"),
            ApiError::Unauthorized => f.write_str("not authenticated"),
            ApiError::Forbidden => f.write_str("forbidden"),
            ApiError::NotFound => f.write_str("not found"),
            ApiError::MethodNotAllowed(_) => f.write_str("method not allowed"),
            ApiError::Database(e) => write!(f, "{e}"),
            ApiError::Internal(e) => f.write_str(e),
            ApiError::Response(status, body) => write!(f, "{status}: {body}"),
        }
    }
}

impl std::error::Error for ApiError {}

impl From<zeste_db::Error> for ApiError {
    fn from(e: zeste_db::Error) -> Self {
        // A regular expression the client sent (`?search=` on a `regex`
        // field) that PostgreSQL cannot read is the client's mistake.
        if let zeste_db::Error::NotFound(_) = e {
            return ApiError::NotFound;
        }
        if let zeste_db::Error::Referenced { .. } = e {
            return ApiError::referenced(&e);
        }
        if let Some(("2201B", message)) = e.sql_state() {
            let cause = message.to_owned();
            return ApiError::BadRequest(Msg::Regex { cause }.into());
        }
        ApiError::Database(e)
    }
}

impl From<zeste_query::Error> for ApiError {
    fn from(e: zeste_query::Error) -> Self {
        ApiError::Database(zeste_db::Error::Query(e))
    }
}

impl ApiError {
    /// A 409 for a deletion refused because rows still point to the
    /// object ([`zeste_db::Error::Referenced`]), naming them:
    /// `{"detail": "…", "referenced_by": "contracts_contract.client_id"}`.
    /// Where Django raises `ProtectedError` (a 500 when nothing catches
    /// it).
    pub fn referenced(e: &zeste_db::Error) -> ApiError {
        let by = match e {
            zeste_db::Error::Referenced { by, .. } => by.as_str(),
            _ => "",
        };
        let detail = Msg::Referenced { by: by.to_owned() }.english();
        ApiError::Response(409, json!({ "detail": detail, "referenced_by": by }))
    }

    /// The headers of the answer besides its content type: a 405's
    /// `Allow`.
    pub fn headers(&self) -> Vec<(String, String)> {
        match self {
            ApiError::MethodNotAllowed(allow) if !allow.is_empty() => {
                vec![("allow".to_owned(), allow.join(", "))]
            }
            _ => Vec::new(),
        }
    }

    /// The HTTP status code.
    pub fn status(&self) -> u16 {
        match self {
            ApiError::BadRequest(_) | ApiError::Validation(_) => 400,
            ApiError::Unauthorized => 401,
            ApiError::Forbidden => 403,
            ApiError::NotFound => 404,
            ApiError::MethodNotAllowed(_) => 405,
            ApiError::Database(e) if busy(e) => 503,
            ApiError::Database(_) | ApiError::Internal(_) => 500,
            ApiError::Response(status, _) => *status,
        }
    }

    /// The JSON body sent to the client, in English. A database error is
    /// logged here.
    pub fn body(&self) -> Value {
        self.body_in(&crate::messages::English)
    }

    /// The JSON body sent to the client, its messages in the language
    /// `lang` says (the request's). A database error is logged here.
    pub fn body_in(&self, lang: &dyn HasLanguage) -> Value {
        let detail = |msg: Msg| json!({ "detail": msg.text(lang) });
        match self {
            ApiError::BadRequest(msg) => json!({ "detail": msg.text(lang) }),
            ApiError::Validation(errors) => errors.to_json_in(lang),
            ApiError::Unauthorized => detail(Msg::Unauthorized),
            ApiError::Forbidden => detail(Msg::Forbidden),
            ApiError::NotFound => detail(Msg::NotFound),
            ApiError::MethodNotAllowed(_) => detail(Msg::MethodNotAllowed),
            ApiError::Response(_, body) => in_language(body, lang),
            ApiError::Internal(e) => {
                tracing::error!(target: "zeste::error", error = %e, "request failed");
                detail(Msg::Internal)
            }
            ApiError::Database(e) if busy(e) => {
                tracing::error!(target: "zeste::error", error = %e, "request failed");
                detail(Msg::Unavailable)
            }
            ApiError::Database(e) => {
                tracing::error!(target: "zeste::error", error = %e, "request failed");
                detail(Msg::Internal)
            }
        }
    }
}

/// No connection to the database in time, or a statement ended past its
/// limit of time ([`zeste_db::Db::within`]): the server is busy, not wrong;
/// a client may try again, or ask for less.
fn busy(e: &zeste_db::Error) -> bool {
    matches!(e, zeste_db::Error::Pool(_)) || e.is_timeout()
}

/// A body of zeste's own written in `lang`: a refused deletion's
/// ([`ApiError::referenced`]), whose `detail` is zeste's sentence on the
/// rows that still point to the object. Any other body as it is.
fn in_language(body: &Value, lang: &dyn HasLanguage) -> Value {
    let Some(by) = body.get("referenced_by").and_then(Value::as_str) else {
        return body.clone();
    };
    let detail = Msg::Referenced { by: by.to_owned() }.text(lang);
    json!({ "detail": detail, "referenced_by": by })
}
