//! How far the index of a project is, pushed to the browser
//! (server-sent events, the browser's `EventSource`).

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use zeste::api::{ApiError, Ctx, LastEventId, Sse};
use zeste::events::Publish;
use zeste::{JsonSchema, SseEvents, actions};

use super::{Project, ProjectId, ProjectResource};

/// How many scans are indexed.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Progress {
    pub done: i32,
    pub of: i32,
}

/// The topic of a project's progress.
pub fn topic(project: ProjectId) -> String {
    format!("project:{project}")
}

// ANCHOR: events
/// What the browser is told, each event by its name: `progress`, then
/// `finished`.
#[derive(Debug, Clone, SseEvents)]
pub enum ProjectEvent {
    Progress(Progress),
    #[sse(name = "finished")]
    Done,
}
// ANCHOR_END: events

impl From<Progress> for ProjectEvent {
    fn from(progress: Progress) -> ProjectEvent {
        match progress.done >= progress.of {
            true => ProjectEvent::Done,
            false => ProjectEvent::Progress(progress),
        }
    }
}

impl ProjectEvent {
    /// Its id, which the browser sends back when it connects again.
    fn id(&self) -> String {
        match self {
            ProjectEvent::Progress(progress) => progress.done.to_string(),
            ProjectEvent::Done => "finished".to_owned(),
        }
    }
}

#[actions(set = Live)]
impl ProjectResource {
    // ANCHOR: live
    /// The progress as it comes, until the last scan.
    #[action(GET, sse)]
    pub async fn live(ctx: &Ctx, project: Project) -> Result<Sse<Progress>, ApiError> {
        let events = ctx.events::<Progress>(&topic(project.id)).await?;
        Ok(Sse::new(events.into_stream()).until(|progress| progress.done >= progress.of))
    }
    // ANCHOR_END: live

    // ANCHOR: resumed
    /// The same, each event named, from the one after the last the browser
    /// received: those it missed are read from the project's row.
    #[action(GET, sse)]
    pub async fn events(
        ctx: &Ctx,
        project: Project,
        last: LastEventId,
    ) -> Result<Sse<ProjectEvent>, ApiError> {
        let since = last.0.and_then(|id| id.parse::<i32>().ok()).unwrap_or(0);
        let next = ctx.events::<Progress>(&topic(project.id)).await?;
        let of = project.scans;
        let missed = (since + 1..=project.indexed).map(move |done| Progress { done, of });
        let events = futures_util::stream::iter(missed).chain(next.into_stream());
        Ok(Sse::new(events.map(ProjectEvent::from))
            .ids(ProjectEvent::id)
            .until(|event| matches!(event, ProjectEvent::Done)))
    }
    // ANCHOR_END: resumed
}
