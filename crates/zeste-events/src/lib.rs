//! Events pushed from one process to the others (feature `events`): a job
//! in `jobs-work` tells a request in `serve` that a run moved on, and the
//! request pushes it to the browser (an SSE action).
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#events
//! .with(zeste::events::Events::new())
//!
//! # // from: examples/services/src/projects/index.rs#publish
//! // From this process, `jobs-work`, to the requests of `serve`.
//! let progress = Progress {
//!     done: project.indexed,
//!     of: project.scans,
//! };
//! ctx.publish(&topic(project.id), &progress).await?;
//!
//! # // from: examples/services/src/projects/progress.rs#live
//! /// The progress as it comes, until the last scan.
//! #[action(GET, sse)]
//! pub async fn live(ctx: &Ctx, project: Project) -> Result<Sse<Progress>, ApiError> {
//!     let events = ctx.events::<Progress>(&topic(project.id)).await?;
//!     Ok(Sse::new(events.into_stream()).until(|progress| progress.done >= progress.of))
//! }
//! ```
//!
//! Carried by PostgreSQL: a publication is `pg_notify('zeste_events', ..)`
//! (the topic and the value, as JSON), sent through the `Db` it is given,
//! so in a transaction it leaves at the commit, or never. Each process
//! listens on one connection of its own (`LISTEN zeste_events`, opened at
//! its first subscription), and gives each event to the subscribers of its
//! topic.
//!
//! A topic is the database schema's: a publication says its `Db`'s
//! schema (`current_schema()`), a subscription hears the topic of its own.
//! An application on one schema sees no difference; two tests, each on a
//! schema of its own, do not hear each other's `project:1`.
//!
//! An event is a nudge, not a record: what is published while nobody
//! listens (no subscriber, a connection lost and opened again) is lost.
//! The state is in the database; an event says when to read it again. A
//! value is 7,900 bytes of JSON at most (PostgreSQL's limit is 8,000).
//!
//! - `hub.rs`: the subscribers by topic, and the listening task.

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

mod hub;

use std::marker::PhantomData;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::broadcast;

use hub::Hub;
use zeste::api::{ApiError, Ctx, Plugin, Services, Setup};
use zeste::db::Db;

/// The channel every event goes through.
pub const CHANNEL: &str = "zeste_events";

/// The most bytes of an event's JSON (its topic and value).
pub const MOST_BYTES: usize = 7_900;

/// The events plugin, and the service a request subscribes with: see the
/// [module](self).
#[derive(Clone, Default)]
pub struct Events {
    hub: Arc<Hub>,
}

impl Events {
    /// The plugin: `.with(Events::new())`.
    pub fn new() -> Events {
        Events::default()
    }

    /// Sends `value` to the subscribers of `topic`, in every process,
    /// when `db`'s transaction commits (at once outside one). A value
    /// whose JSON is over [`MOST_BYTES`] is refused.
    pub async fn publish<T: Serialize + ?Sized>(
        db: &Db,
        topic: &str,
        value: &T,
    ) -> Result<(), ApiError> {
        let payload = hub::payload(topic, value)?;
        let params = [
            zeste::query::Value::Text(CHANNEL.to_owned()),
            zeste::query::Value::Text(payload),
        ];
        // The schema before the event, in the same statement: a topic is
        // the schema's (`hub::scoped`).
        let _: Vec<(String,)> = db
            .query_sql(
                "SELECT pg_notify($1, current_schema() || chr(31) || $2)::text",
                &params,
            )
            .await?;
        Ok(())
    }

    /// The events of `topic` from now on, read as `T` (an event that is
    /// not one is skipped, and logged). The first subscription of the
    /// process opens its listening connection, with `db`'s settings.
    pub async fn subscribe<T: DeserializeOwned>(
        &self,
        db: &Db,
        topic: &str,
    ) -> Result<EventStream<T>, ApiError> {
        let (key, receiver) = self.hub.subscribe(db, topic).await?;
        Ok(EventStream {
            receiver,
            topic: topic.to_owned(),
            key,
            hub: self.hub.clone(),
            _of: PhantomData,
        })
    }
}

impl Plugin for Events {
    fn install(self, setup: &mut Setup<'_>) {
        setup.service(self);
    }
}

/// The events of one topic ([`Events::subscribe`]), as they come.
pub struct EventStream<T> {
    receiver: broadcast::Receiver<Arc<str>>,
    topic: String,
    /// The topic in its schema: the hub's key.
    key: String,
    hub: Arc<Hub>,
    _of: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned> EventStream<T> {
    /// The next event; `None` when the events plugin is gone. Events
    /// missed by a subscriber too slow to read them are skipped (and
    /// logged).
    pub async fn next(&mut self) -> Option<T> {
        loop {
            match self.receiver.recv().await {
                Ok(value) => match serde_json::from_str::<T>(&value) {
                    Ok(event) => return Some(event),
                    Err(error) => tracing::warn!(
                        target: "zeste::events",
                        "an event of {} is not a {}: {error}",
                        self.topic,
                        std::any::type_name::<T>()
                    ),
                },
                Err(broadcast::error::RecvError::Lagged(missed)) => tracing::warn!(
                    target: "zeste::events",
                    "{missed} events of {} missed: read too slowly",
                    self.topic
                ),
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }

    /// The same, as a stream (what an SSE action sends).
    pub fn into_stream(self) -> impl futures_util::Stream<Item = T> + Send + 'static
    where
        T: Send + 'static,
    {
        futures_util::stream::unfold(self, |mut events| async move {
            events.next().await.map(|event| (event, events))
        })
    }
}

impl<T> Drop for EventStream<T> {
    fn drop(&mut self) {
        // Its topic forgotten with its last subscriber.
        self.hub.unsubscribed(&self.key, &self.receiver);
    }
}

/// `ctx.publish(..)` and `ctx.events(..)`, for a request's [`Ctx`] and a
/// job's `JobCtx`: [`Events`] through the context's database and services.
pub trait Publish {
    /// The context's database: a publication leaves with its transaction.
    fn events_db(&self) -> &Db;
    /// The context's services, where the plugin is.
    fn events_services(&self) -> &Services;

    /// [`Events::publish`] on the context's database.
    fn publish<T: Serialize + Sync + ?Sized>(
        &self,
        topic: &str,
        value: &T,
    ) -> impl Future<Output = Result<(), ApiError>> + Send
    where
        Self: Sync,
    {
        async move { Events::publish(self.events_db(), topic, value).await }
    }

    /// [`Events::subscribe`], the plugin found in the context's services.
    fn events<T: DeserializeOwned>(
        &self,
        topic: &str,
    ) -> impl Future<Output = Result<EventStream<T>, ApiError>> + Send
    where
        Self: Sync,
    {
        async move {
            let events = self.events_services().get::<Events>().ok_or_else(|| {
                ApiError::Internal(
                    "no events: add the plugin, `.with(zeste::events::Events::new())`".to_owned(),
                )
            })?;
            events.subscribe(self.events_db(), topic).await
        }
    }
}

impl Publish for Ctx {
    fn events_db(&self) -> &Db {
        &self.db
    }

    fn events_services(&self) -> &Services {
        &self.services
    }
}

#[cfg(feature = "jobs")]
impl Publish for zeste_jobs::JobCtx {
    fn events_db(&self) -> &Db {
        &self.db
    }

    fn events_services(&self) -> &Services {
        &self.services
    }
}
