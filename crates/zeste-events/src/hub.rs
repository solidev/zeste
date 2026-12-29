//! The subscribers of each topic in this process, and the task that
//! listens for the events of every process and gives each to its topic's
//! subscribers.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::broadcast;
use zeste::db::locks::Held as _;

use super::{CHANNEL, MOST_BYTES};
use zeste::api::ApiError;
use zeste::db::{Db, Listener};

/// Events kept for a subscriber that has not read them yet.
const KEPT: usize = 256;

/// The topics and their subscribers; the listening task, once started.
#[derive(Default)]
pub(super) struct Hub {
    topics: Mutex<HashMap<String, broadcast::Sender<Arc<str>>>>,
    listening: tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
}

/// An event as it travels: its topic, its value.
#[derive(Serialize, serde::Deserialize)]
struct Sent<V> {
    t: String,
    v: V,
}

/// The JSON a publication sends; refused over [`MOST_BYTES`].
pub(super) fn payload<T: Serialize + ?Sized>(topic: &str, value: &T) -> Result<String, ApiError> {
    let payload = serde_json::to_string(&Sent {
        t: topic.to_owned(),
        v: value,
    })
    .map_err(|e| ApiError::Internal(format!("an event of {topic}: {e}")))?;
    match payload.len() > MOST_BYTES {
        true => Err(ApiError::Internal(format!(
            "an event of {topic} is {} bytes of JSON, over the {MOST_BYTES} an event carries \
             (PostgreSQL's notifications hold 8,000): send its key, and read the rest from \
             the database",
            payload.len()
        ))),
        false => Ok(payload),
    }
}

impl Hub {
    /// A receiver of `topic`'s events; the listening started first, so
    /// that what is published after this returns is received.
    /// Gives the topic's key too (the topic in `db`'s schema).
    pub(super) async fn subscribe(
        self: &Arc<Self>,
        db: &Db,
        topic: &str,
    ) -> Result<(String, broadcast::Receiver<Arc<str>>), ApiError> {
        self.listen(db).await?;
        let schema: Vec<(String,)> = db.query_sql("SELECT current_schema()::text", &[]).await?;
        let schema = schema.first().map_or("public", |(s,)| s.as_str());
        let key = scoped(schema, topic);
        let mut topics = self.topics.held();
        let sender = topics
            .entry(key.clone())
            .or_insert_with(|| broadcast::channel(KEPT).0);
        Ok((key, sender.subscribe()))
    }

    /// `receiver` is dropped: its topic forgotten when it was the last.
    pub(super) fn unsubscribed(&self, topic: &str, receiver: &broadcast::Receiver<Arc<str>>) {
        let _ = receiver;
        let mut topics = self.topics.held();
        if topics
            .get(topic)
            .is_some_and(|sender| sender.receiver_count() <= 1)
        {
            topics.remove(topic);
        }
    }

    /// Starts the listening task, unless it runs: the connection opened
    /// here, its error the subscription's.
    async fn listen(self: &Arc<Self>, db: &Db) -> Result<(), ApiError> {
        let mut listening = self.listening.lock().await;
        if listening.as_ref().is_some_and(|task| !task.is_finished()) {
            return Ok(());
        }
        let listener = db.listen(CHANNEL).await?;
        let hub = Arc::downgrade(self);
        *listening = Some(tokio::spawn(listened(hub, db.clone(), listener)));
        Ok(())
    }

    /// Gives an event to its topic's subscribers, in its schema's.
    fn dispatch(&self, payload: &str) {
        // `schema␟json`; a process of an older zeste sends the JSON alone,
        // of the default schema.
        let (schema, json) = payload.split_once('\u{1f}').unwrap_or(("public", payload));
        let Ok(sent) = serde_json::from_str::<Sent<Box<serde_json::value::RawValue>>>(json) else {
            tracing::warn!(target: "zeste::events", "not an event: {payload}");
            return;
        };
        if let Some(sender) = self.topics.held().get(&scoped(schema, &sent.t)) {
            let _ = sender.send(Arc::from(sent.v.get()));
        }
    }
}

/// A topic in a schema: the key of its subscribers.
fn scoped(schema: &str, topic: &str) -> String {
    format!("{schema}\u{1f}{topic}")
}

/// The listening task: the events given to their topics, the connection
/// opened again when it is lost (waiting longer each time, 30 seconds at
/// most); ends with the hub.
async fn listened(hub: Weak<Hub>, db: Db, mut listener: Listener) {
    let mut wait = Duration::from_secs(1);
    loop {
        while let Some(payload) = listener.next().await {
            let Some(hub) = hub.upgrade() else { return };
            hub.dispatch(&payload);
            wait = Duration::from_secs(1);
        }
        tracing::warn!(target: "zeste::events", "the events' connection was lost: opened again");
        loop {
            if hub.strong_count() == 0 {
                return;
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(Duration::from_secs(30));
            match db.listen(CHANNEL).await {
                Ok(opened) => {
                    listener = opened;
                    break;
                }
                Err(error) => {
                    tracing::warn!(target: "zeste::events", "the events' connection: {error}")
                }
            }
        }
    }
}
