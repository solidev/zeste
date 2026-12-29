//! `db.listen(channel)`: PostgreSQL's notifications (`LISTEN`), on a
//! connection of their own, outside the pool: what carries an event from
//! one process to another (`NOTIFY`, `pg_notify`).
//!
//! A notification is sent when the transaction that sent it commits, and
//! only to the connections listening then: what is sent while nobody
//! listens (between a lost connection and the next) is lost.

use tokio::sync::mpsc;
use tokio_postgres::AsyncMessage;

use super::Db;
use crate::Error;

/// A connection listening to a channel ([`Db::listen`]): its
/// notifications' payloads, as they come.
pub struct Listener {
    /// Kept: the connection lives as long as its client.
    _client: tokio_postgres::Client,
    payloads: mpsc::UnboundedReceiver<String>,
}

impl Db {
    /// Opens a connection of its own (with this `Db`'s settings, outside
    /// its pool) and listens to `channel` on it. A test's pinned `Db`
    /// listens too, but what its transaction notifies is never sent: it
    /// never commits.
    pub async fn listen(&self, channel: &str) -> Result<Listener, Error> {
        let (client, mut connection) = self.role.config.connect(tokio_postgres::NoTls).await?;
        let (sender, payloads) = mpsc::unbounded_channel();
        // The connection's messages, read as they come; ends with it.
        tokio::spawn(async move {
            let mut messages = std::pin::pin!(futures_util::stream::poll_fn(move |cx| {
                connection.poll_message(cx)
            }));
            use futures_util::StreamExt as _;
            while let Some(Ok(message)) = messages.next().await {
                if let AsyncMessage::Notification(notification) = message
                    && sender.send(notification.payload().to_owned()).is_err()
                {
                    break;
                }
            }
        });
        let quoted = channel.replace('"', "\"\"");
        client
            .batch_execute(&format!("LISTEN \"{quoted}\""))
            .await?;
        Ok(Listener {
            _client: client,
            payloads,
        })
    }
}

impl Listener {
    /// The next notification's payload; `None` once the connection is
    /// lost.
    pub async fn next(&mut self) -> Option<String> {
        self.payloads.recv().await
    }
}
