//! How large a request's body may be: `ZESTE_BODY_LIMIT` for every route
//! ([`body_limit`], 32 MiB by default), unless the route says its own (an
//! action's `body_limit = "2 GiB"`, a resource's for its writes, a
//! plugin's [`Route::body_limit`](crate::Route::body_limit)): what the
//! adapters read up to ([`limit_of`]), and the `413` past it.

use super::{Answer, Operation};
use crate::serve::Served;

/// The largest body read: `ZESTE_BODY_LIMIT` bytes, 32 MiB by default.
pub fn body_limit() -> usize {
    static LIMIT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| {
        // A value that cannot be read is said when the application
        // starts (`settings::problems`).
        let limit = zeste_db::settings::body_limit().ok().flatten();
        limit.unwrap_or(32 << 20)
    })
}

/// The largest body `operation` of `served` reads: its action's own
/// limit, its resource's for a creation or an update, else
/// [`body_limit`].
pub fn limit_of(served: &dyn Served, operation: &Operation) -> usize {
    let own = match operation {
        Operation::Action { transfer, .. } => transfer.body_limit,
        Operation::Create | Operation::Update { .. } => served.body_limit(),
        _ => None,
    };
    own.map_or_else(body_limit, saturated)
}

/// How an adapter reads a request's body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Whole, up to this many bytes: a `413` past them.
    Whole(usize),
    /// Not at all: an action that reads it as it comes
    /// ([`Uploads`](crate::Uploads)), which counts it.
    Streamed,
}

/// How the adapters read the body of `operation` of `served`.
pub fn reading_of(served: &dyn Served, operation: &Operation) -> Reading {
    match operation {
        Operation::Action { transfer, .. } if transfer.uploads.is_some() => Reading::Streamed,
        _ => Reading::Whole(limit_of(served, operation)),
    }
}

/// A limit in bytes as a `usize`: the largest one on a 32-bit target.
pub(crate) fn saturated(bytes: u64) -> usize {
    usize::try_from(bytes).unwrap_or(usize::MAX)
}

/// The answer to a body past the limit, in English.
pub fn too_large() -> Answer {
    too_large_in(&crate::messages::English)
}

/// The same, in the language `lang` says (the request's).
pub fn too_large_in(lang: &dyn zeste_query::translate::HasLanguage) -> Answer {
    use zeste_query::translate::Translate;
    let detail = crate::Msg::TooLarge.text(lang);
    Answer::value(413, &serde_json::json!({ "detail": detail }))
}
