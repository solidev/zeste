//! Where a stream resumes: the id of the last event the browser received,
//! which its `EventSource` sends back (`Last-Event-ID`) when it connects
//! again.

use crate::auth::Ctx;

/// The request's `Last-Event-ID`: an argument an `sse` action takes by its
/// type, `None` on a first connection (or before any event had an id,
/// [`Sse::ids`](super::Sse::ids)).
///
/// zeste keeps no event: the action says where the stream starts again,
/// from its own state (a job's step, read from the database).
///
/// ```ignore
/// # // from: examples/services/src/projects/progress.rs#resumed
/// /// The same, each event named, from the one after the last the browser
/// /// received: those it missed are read from the project's row.
/// #[action(GET, sse)]
/// pub async fn events(
///     ctx: &Ctx,
///     project: Project,
///     last: LastEventId,
/// ) -> Result<Sse<ProjectEvent>, ApiError> {
///     let since = last.0.and_then(|id| id.parse::<i32>().ok()).unwrap_or(0);
///     let next = ctx.events::<Progress>(&topic(project.id)).await?;
///     let of = project.scans;
///     let missed = (since + 1..=project.indexed).map(move |done| Progress { done, of });
///     let events = futures_util::stream::iter(missed).chain(next.into_stream());
///     Ok(Sse::new(events.map(ProjectEvent::from))
///         .ids(ProjectEvent::id)
///         .until(|event| matches!(event, ProjectEvent::Done)))
/// }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastEventId(pub Option<String>);

impl LastEventId {
    /// The id the request `ctx` serves sent: what the `#[actions]` macro
    /// gives an argument of type `LastEventId`.
    #[doc(hidden)]
    pub fn of(ctx: &Ctx) -> LastEventId {
        LastEventId(ctx.take_last_event_id())
    }
}
