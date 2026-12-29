//! How an entry reaches the [`Sink`](super::Sink): into a bounded channel,
//! written in batches by a task started with the first entry (`writer`),
//! dropped and counted when the channel is full; at once in a test's
//! pinned database.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use tokio::sync::{mpsc, oneshot};

use super::{Audit, Entry, Inner, Message};
use zeste::db::Db;

impl Audit {
    /// Hands `entry` to the writing task, started with the first entry;
    /// drops and counts it when the channel is full.
    pub(super) fn send(&self, db: &Db, entry: Entry) {
        let sender = self.inner.sender.get_or_init(|| {
            let (sender, receiver) = mpsc::channel(self.inner.capacity);
            tokio::spawn(writer(self.inner.clone(), db.clone(), receiver));
            sender
        });
        if sender.try_send(Message::Entry(Box::new(entry))).is_err() {
            let dropped = self.inner.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            if dropped == 1 || dropped.is_multiple_of(1000) {
                tracing::warn!(target: "zeste::audit", dropped, "audit log full: entries dropped");
            }
        }
    }

    /// Writes `entry` at once, in the caller's database: for a test's
    /// pinned connection, where a task would wait on the test.
    pub(super) async fn write_now(&self, db: &Db, entry: Entry) {
        match self
            .inner
            .sink
            .write(db, std::slice::from_ref(&entry))
            .await
        {
            Ok(()) => {
                self.inner.written.fetch_add(1, Ordering::Relaxed);
            }
            Err(error) => {
                tracing::error!(target: "zeste::audit", error, lost = 1, "audit log not written");
            }
        }
    }
}

/// The task that writes the entries: a batch when it is full, when a
/// flush asks, when the channel closes, or every interval.
async fn writer(inner: Arc<Inner>, db: Db, mut receiver: mpsc::Receiver<Message>) {
    let mut batch: Vec<Entry> = Vec::new();
    let mut waiting: Vec<oneshot::Sender<()>> = Vec::new();
    let mut since = Instant::now();
    loop {
        let message = tokio::time::timeout(inner.interval, receiver.recv()).await;
        let closed = matches!(message, Ok(None));
        match message {
            Ok(Some(Message::Entry(entry))) => batch.push(*entry),
            Ok(Some(Message::Flush(done))) => waiting.push(done),
            Ok(None) | Err(_) => {}
        }
        let due = batch.len() >= inner.batch
            || !waiting.is_empty()
            || closed
            || since.elapsed() >= inner.interval;
        if due {
            if !batch.is_empty() {
                match inner.sink.write(&db, &batch).await {
                    Ok(()) => {
                        inner
                            .written
                            .fetch_add(batch.len() as u64, Ordering::Relaxed);
                    }
                    Err(error) => {
                        tracing::error!(target: "zeste::audit", error, lost = batch.len(), "audit log not written");
                    }
                }
                batch.clear();
            }
            for done in waiting.drain(..) {
                let _ = done.send(());
            }
            since = Instant::now();
        }
        if closed {
            return;
        }
    }
}
