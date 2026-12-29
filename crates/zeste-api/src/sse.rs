//! Server-sent events: an action that answers a stream of events
//! (`#[action(GET, sse)]` returning [`Sse<T>`]), pushed to the browser as
//! they come (`text/event-stream`, the browser's `EventSource`).
//!
//! ```ignore
//! # // from: examples/services/src/projects/progress.rs#live
//! /// The progress as it comes, until the last scan.
//! #[action(GET, sse)]
//! pub async fn live(ctx: &Ctx, project: Project) -> Result<Sse<Progress>, ApiError> {
//!     let events = ctx.events::<Progress>(&topic(project.id)).await?;
//!     Ok(Sse::new(events.into_stream()).until(|progress| progress.done >= progress.of))
//! }
//! ```
//!
//! The action's rules, mode and object are checked before the stream
//! starts: a 401, a 403 or a 404 as any action. Each event is `data:
//! <json>`, with `event: <name>` first when it has a name: one for every
//! event ([`Sse::named`]), or each its own, a variant of an enum of events
//! (`#[derive(SseEvents)]`, its value alone the data); `id: <id>` with
//! [`Sse::ids`], what the browser sends back as `Last-Event-ID` when it
//! connects again. [`Sse::retry`] opens the stream with `retry: <ms>`. A
//! comment every 15 seconds keeps the connection open through proxies.
//! The stream ends with its events, at the first event [`Sse::until`]
//! accepts (sent), when the client goes, or after [`Sse::timeout`] (an
//! hour by default): the browser's `EventSource` then connects again.

use std::pin::Pin;
use std::time::Duration;

use futures_util::{Stream, StreamExt as _};
use serde::Serialize;
use serde_json::{Value, json};

use crate::auth::Ctx;
use crate::call::{Answer, Bytes};
use crate::error::ApiError;
use crate::openapi::{Components, JsonSchema};

mod frame;
mod last;
mod named;

pub use last::LastEventId;

pub(crate) use named::NAMES;
#[doc(hidden)]
pub use named::{EVENTS, events_schema};

/// How often a comment keeps the connection open.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// How long a stream lasts when it does not say.
const TIMEOUT: Duration = Duration::from_secs(3600);

/// The key of the marker an `Sse<T>`'s schema carries: the document writes
/// `text/event-stream`, the schema of `T` its events'.
pub const MARKER: &str = "x-zeste-sse";

/// What ends a stream at an event ([`Sse::until`]).
type Last<T> = Box<dyn Fn(&T) -> bool + Send + Sync>;

/// What gives an event its id ([`Sse::ids`]).
type Ids<T> = Box<dyn Fn(&T) -> String + Send + Sync>;

/// Events of type `T` answered as they come: see the [module](self).
pub struct Sse<T> {
    events: Pin<Box<dyn Stream<Item = T> + Send>>,
    name: Option<&'static str>,
    until: Option<Last<T>>,
    ids: Option<Ids<T>>,
    retry: Option<Duration>,
    timeout: Duration,
    keep_alive: Duration,
}

impl<T: Serialize + Send + 'static> Sse<T> {
    /// The events of `events`, each sent as it comes.
    pub fn new(events: impl Stream<Item = T> + Send + 'static) -> Sse<T> {
        Sse {
            events: Box::pin(events),
            name: None,
            until: None,
            ids: None,
            retry: None,
            timeout: TIMEOUT,
            keep_alive: KEEP_ALIVE,
        }
    }

    /// Each event sent with this name (`event: progress`): what the
    /// browser's `addEventListener("progress", ..)` hears. An event of an
    /// enum of events (`#[derive(SseEvents)]`) names itself instead.
    pub fn named(mut self, name: &'static str) -> Sse<T> {
        self.name = Some(name);
        self
    }

    /// Ends the stream at the first event `last` accepts, once sent (a
    /// run done, a train arrived).
    pub fn until(mut self, last: impl Fn(&T) -> bool + Send + Sync + 'static) -> Sse<T> {
        self.until = Some(Box::new(last));
        self
    }

    /// Each event sent with the id `ids` gives it (`id: 3`: a sequence, a
    /// run's step): what the browser sends back as `Last-Event-ID` when it
    /// connects again (`zeste::api::LastEventId`). An id with a line break
    /// cannot be sent: the event goes without it, and a warning is logged.
    pub fn ids(mut self, ids: impl Fn(&T) -> String + Send + Sync + 'static) -> Sse<T> {
        self.ids = Some(Box::new(ids));
        self
    }

    /// Tells the browser to wait `delay` before it connects again once
    /// the stream ends (`retry: 5000`, sent first); the browser's own
    /// (about 3 seconds) otherwise.
    pub fn retry(mut self, delay: Duration) -> Sse<T> {
        self.retry = Some(delay);
        self
    }

    /// Ends the stream after `timeout` (an hour by default).
    pub fn timeout(mut self, timeout: Duration) -> Sse<T> {
        self.timeout = timeout;
        self
    }

    /// A comment sent after `every` without an event (15 seconds by
    /// default), which keeps proxies from closing the connection.
    pub fn keep_alive(mut self, every: Duration) -> Sse<T> {
        self.keep_alive = every.max(Duration::from_millis(1));
        self
    }

    /// The answer: `text/event-stream`, never cached, never buffered by a
    /// proxy (`X-Accel-Buffering: no`).
    pub fn into_answer(self) -> Answer {
        let deadline = tokio::time::Instant::now() + self.timeout;
        let retry = self.retry.map(|delay| Ok(Bytes::from(frame::retry(delay))));
        let state = (self, false);
        let pieces = futures_util::stream::unfold(state, move |(mut sse, done)| async move {
            if done {
                return None;
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                return None;
            }
            match tokio::time::timeout(sse.keep_alive.min(left), sse.events.next()).await {
                Ok(Some(event)) => {
                    let last = sse.until.as_ref().is_some_and(|until| until(&event));
                    let piece = sse.frame(&event);
                    Some((piece, (sse, last)))
                }
                Ok(None) => None,
                Err(_) if left <= sse.keep_alive => None,
                Err(_) => Some((Ok(Bytes::from_static(frame::KEEP_ALIVE)), (sse, false))),
            }
        });
        let pieces = futures_util::stream::iter(retry).chain(pieces);
        let mut answer = Answer::streamed(200, "text/event-stream", pieces);
        answer.set_header("cache-control", "no-cache");
        answer.set_header("x-accel-buffering", "no");
        answer
    }

    /// One event as the stream writes it: its name, its id, its data
    /// (JSON, one line), a blank line.
    fn frame(&self, event: &T) -> Result<Bytes, std::io::Error> {
        // An event of an enum of events names itself; any other is sent
        // whole, under `named`'s name.
        let (name, data) = match named::split(event) {
            Some((name, data)) => (Some(name), data),
            None => (
                self.name,
                serde_json::to_string(event).map_err(std::io::Error::other)?,
            ),
        };
        let id = self
            .ids
            .as_ref()
            .and_then(|ids| frame::checked_id(ids(event)));
        let frame = frame::event(name, id.as_deref(), &data);
        Ok(Bytes::from(frame))
    }
}

/// What an `sse` action answers: [`Sse<T>`], and nothing else.
#[diagnostic::on_unimplemented(
    message = "an `sse` action answers `Sse<T>`, its events as they come: `{Self}` is not one",
    note = "answer `Ok(Sse::new(events))`, or remove `sse` to answer JSON"
)]
pub trait Events {
    /// The answer that sends them.
    fn into_answer(self) -> Answer;
}

impl<T: Serialize + Send + 'static> Events for Sse<T> {
    fn into_answer(self) -> Answer {
        Sse::into_answer(self)
    }
}

/// What the `sse` action's handler does with its answer: the stream is
/// kept in the request's context, and the pipeline answers it
/// ([`Ctx::take_streamed`]).
#[doc(hidden)]
pub fn answered(ctx: &Ctx, events: impl Events) -> Result<Value, ApiError> {
    ctx.keep_streamed(events.into_answer());
    Ok(Value::Null)
}

/// Never serialized: an action that answers an `Sse` without `sse` does
/// not compile (its `EVENTS` is checked). Written so that the sentence
/// that says so is the only error.
impl<T> Serialize for Sse<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_unit()
    }
}

/// Its schema is its events': the document writes `text/event-stream`.
impl<T: JsonSchema> JsonSchema for Sse<T> {
    fn schema(components: &mut Components) -> Value {
        json!({ MARKER: T::schema(components) })
    }

    const ANY_JSON: bool = T::ANY_JSON;
    const EVENTS: bool = true;
}

/// An answer's `content` in the document: JSON of `schema`, or, for an
/// [`Sse`], `text/event-stream`, each event's data of the schema it carries
/// (`itemSchema`, OpenAPI 3.2's name for it).
pub fn content(schema: Value) -> Value {
    match schema.get(MARKER) {
        Some(event) => json!({
            "text/event-stream": {
                "schema": { "type": "string" },
                "itemSchema": event,
            }
        }),
        None => json!({ "application/json": { "schema": schema } }),
    }
}
