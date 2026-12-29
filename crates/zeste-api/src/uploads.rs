//! A multipart body read as it comes: an action's argument [`Uploads`].
//!
//! ```ignore
//! # // from: examples/services/src/projects/scans.rs#uploads
//! #[actions(set = Scans)]
//! impl ProjectResource {
//!     /// Sends scans: each stored as it comes, never held whole. Their names.
//!     #[action(POST, path = "scans", body_limit = "2 GiB", parts(scans = "files"))]
//!     pub async fn scans(
//!         ctx: &Ctx,
//!         project: Project,
//!         mut uploads: Uploads,
//!     ) -> Result<Vec<String>, ApiError> {
//!         let folder = scans_folder(project.id);
//!         let mut names = Vec::new();
//!         while let Some(part) = uploads.next().await? {
//!             let name = part.safe_file_name().ok_or(ApiError::NotFound)?;
//!             part.save(storage(ctx)?, &format!("{folder}/{name}"))
//!                 .await?;
//!             names.push(name);
//!         }
//!         Ok(names)
//!     }
//! }
//! ```
//!
//! The adapters do not read such an action's body: the action's rules,
//! its mode, its parameters and its object are checked first (a refused
//! request sends its 800 MB for nothing, but none of it is read), then
//! the action reads the parts one by one, each [`Part`]'s bytes as they
//! come, never the body whole. Its limit is the action's `body_limit`
//! (else `ZESTE_BODY_LIMIT`), counted as it is read: past it, a `413`, the
//! part being written removed. The tests' client gives the body whole,
//! read the same way.

mod part;

pub use part::{Part, Saved, refused};

use serde_json::json;

use crate::auth::Ctx;
use crate::call::{Bytes, Pieces};
use crate::error::ApiError;
use crate::messages::Msg;

/// The body of an action that reads [`Uploads`], as the pipeline hands it
/// over: its pieces, its type, its limit.
pub(crate) struct Sent {
    pub(crate) pieces: Pieces,
    pub(crate) content_type: String,
    pub(crate) limit: usize,
}

/// A multipart body (`multipart/form-data`), read part after part as it
/// comes: see [the module](self).
pub struct Uploads {
    form: multer::Multipart<'static>,
    refusals: Refusals,
}

impl Uploads {
    /// The body of the request `ctx` serves: what the `#[actions]` macro
    /// gives an argument of type `Uploads`. Read once: a second is empty.
    #[doc(hidden)]
    pub fn of(ctx: &Ctx) -> Result<Uploads, ApiError> {
        use zeste_query::translate::Translate as _;
        let Some(sent) = ctx.take_body() else {
            return Err(bad_form(Msg::FormNoPart));
        };
        let boundary =
            multer::parse_boundary(&sent.content_type).map_err(|_| bad_form(Msg::FormBoundary))?;
        let limit = multer::SizeLimit::new().whole_stream(sent.limit as u64);
        let constraints = multer::Constraints::new().size_limit(limit);
        let pieces = Paced {
            pieces: sent.pieces,
            yielded: false,
        };
        let form = multer::Multipart::with_constraints(pieces, boundary, constraints);
        let refusals = Refusals {
            too_large: Msg::TooLarge.text(ctx).into_owned(),
        };
        Ok(Uploads { form, refusals })
    }

    /// The next part, `None` after the last. The part before it is done
    /// with: what was not read of it is skipped.
    pub async fn next(&mut self) -> Result<Option<Part>, ApiError> {
        match self.form.next_field().await {
            Ok(field) => Ok(field.map(|field| Part::new(field, self.refusals.clone()))),
            Err(error) => Err(self.refusals.of(error)),
        }
    }
}

/// The body's pieces, one per poll: the parser reads what is ready until
/// it is not, and a client fast enough would have it read the whole body
/// into its buffer. After each piece, this one says "not ready" once (and
/// asks to be polled again at once): the parser holds a piece at a time.
struct Paced {
    pieces: Pieces,
    yielded: bool,
}

impl futures_core::Stream for Paced {
    type Item = Result<Bytes, std::io::Error>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        use std::task::Poll;
        if self.yielded {
            self.yielded = false;
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        let polled = self.pieces.as_mut().poll_next(cx);
        self.yielded = matches!(polled, Poll::Ready(Some(_)));
        polled
    }
}

/// What a body that cannot be read is answered, in the request's language.
#[derive(Clone)]
pub(crate) struct Refusals {
    /// The `413`'s text.
    too_large: String,
}

impl Refusals {
    /// The answer to `error`: a `413` past the limit, a `400` for a form
    /// that does not read.
    pub(crate) fn of(&self, error: multer::Error) -> ApiError {
        use multer::Error as E;
        let problem = match error {
            E::StreamSizeExceeded { .. } | E::FieldSizeExceeded { .. } => {
                return ApiError::Response(413, json!({ "detail": self.too_large }));
            }
            E::StreamReadFailed(_) => {
                return ApiError::BadRequest(Msg::UnreadableBody.into());
            }
            E::NoBoundary | E::NoMultipart | E::DecodeContentType(_) => Msg::FormBoundary,
            E::IncompleteHeaders
            | E::ReadHeaderFailed(_)
            | E::DecodeHeaderName { .. }
            | E::DecodeHeaderValue { .. } => Msg::FormHeaders,
            E::IncompleteStream | E::IncompleteFieldData { .. } => Msg::FormEnd,
            _ => Msg::FormLine,
        };
        bad_form(problem)
    }
}

/// A `400`: the form does not read, for `problem`.
fn bad_form(problem: Msg) -> ApiError {
    let problem = Box::new(problem.into());
    ApiError::BadRequest(Msg::InvalidForm { problem }.into())
}

/// The body of `request`, for an action that reads it as it comes: the
/// adapter's stream, or the bytes the tests' client gave.
pub(crate) fn sent(request: &crate::call::Request, limit: usize) -> Sent {
    let pieces: Pieces = match request.incoming.as_ref().and_then(|s| s.take()) {
        Some(pieces) => pieces,
        None => {
            let bytes = Bytes::from(request.body.clone());
            Box::pin(futures_util::stream::once(async move { Ok(bytes) }))
        }
    };
    Sent {
        pieces,
        content_type: request.header("content-type").unwrap_or("").to_owned(),
        limit,
    }
}
