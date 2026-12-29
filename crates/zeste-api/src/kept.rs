//! What an action's handler keeps in the request's context for the
//! pipeline to answer instead of its JSON ([`Kept`]): an `sse` action's
//! stream, a file ([`Download`]); and what the pipeline keeps for the
//! action from its request (a body read as it comes, `Last-Event-ID`). The handler has no request; the
//! pipeline has it, and answers what was kept ([`answer`]).

use std::sync::PoisonError;

use serde_json::Value;

use crate::auth::Ctx;
use crate::call::{Answer, Request};
use crate::download::Download;
use crate::error::ApiError;

/// What an action kept: one at most of each.
#[derive(Default)]
pub(crate) struct Kept {
    answer: Option<Answer>,
    download: Option<Download>,
    /// The body of an action that reads it as it comes, unread.
    body: Option<crate::uploads::Sent>,
    /// The request's `Last-Event-ID`: what an `sse` action resumes from.
    last_event_id: Option<String>,
}

impl Ctx {
    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps `answer` as the request's, instead of the action's JSON: what
    /// an `sse` action's handler does with its stream.
    pub fn keep_streamed(&self, answer: Answer) {
        self.kept().answer = Some(answer);
    }

    /// The answer an action kept ([`Ctx::keep_streamed`]), taken.
    pub fn take_streamed(&self) -> Option<Answer> {
        self.kept().answer.take()
    }

    /// Keeps the file an action answers: what a file action's handler
    /// does ([`crate::download::answered`]).
    pub(crate) fn keep_download(&self, download: Download) {
        self.kept().download = Some(download);
    }

    fn take_download(&self) -> Option<Download> {
        self.kept().download.take()
    }

    /// Keeps the body of an action that reads [`Uploads`](crate::Uploads),
    /// unread, for its handler.
    pub(crate) fn keep_body(&self, sent: crate::uploads::Sent) {
        self.kept().body = Some(sent);
    }

    /// The body kept for the action ([`Ctx::keep_body`]), taken.
    pub(crate) fn take_body(&self) -> Option<crate::uploads::Sent> {
        self.kept().body.take()
    }

    /// Keeps the `Last-Event-ID` the browser sent, for an `sse` action's
    /// [`LastEventId`](crate::LastEventId).
    pub(crate) fn keep_last_event_id(&self, id: Option<&str>) {
        self.kept().last_event_id = id.map(str::to_owned);
    }

    /// The `Last-Event-ID` kept ([`Ctx::keep_last_event_id`]), taken.
    pub(crate) fn take_last_event_id(&self) -> Option<String> {
        self.kept().last_event_id.take()
    }
}

/// An action's answer: what it kept (a stream, a file), else its JSON
/// `out` with `status`.
pub(crate) async fn answer(
    ctx: &Ctx,
    request: &Request,
    status: u16,
    out: &Value,
) -> Result<Answer, ApiError> {
    if let Some(streamed) = ctx.take_streamed() {
        return Ok(streamed);
    }
    match ctx.take_download() {
        Some(download) => crate::download::answer(ctx, request, status, download).await,
        None => Ok(Answer::value(status, out)),
    }
}

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kept")
            .field("answer", &self.answer.is_some())
            .field("download", &self.download)
            .field("body", &self.body.is_some())
            .field("last_event_id", &self.last_event_id)
            .finish()
    }
}
