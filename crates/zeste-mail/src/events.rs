//! What happens to a message after it is sent: an [`Event`] of an
//! [`EventKind`], read from a request by a transport's [`Webhook`], and
//! given by the mailer to a [`Sink`] (by default the table `zeste_mail`,
//! `table.rs`).

use jiff::Timestamp;
use serde::Serialize;

use super::{Message, Sent};
use zeste::api::{BoxFuture, Request};
use zeste::db::Db;

/// Reads the events a transport posts.
pub trait Webhook: Send + Sync + 'static {
    /// Below the mailer's events path: `mailgun` is `/mail/events/mailgun`.
    fn name(&self) -> &'static str;
    /// The events of a request, once its signature is checked; `Err` for a
    /// request the transport did not send.
    fn read(&self, request: &Request) -> Result<Vec<Event>, String>;
}

/// What happened to a message after it was sent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    /// The transport's id of the message.
    pub message: String,
    /// The application's, as sent.
    pub reference: Option<String>,
    /// What happened.
    pub kind: EventKind,
    /// When it happened, as the transport says.
    pub at: Timestamp,
    /// The error, the link clicked.
    pub detail: Option<String>,
}

/// What happened to a message: the statuses `zeste_mail` records, from
/// `accepted` to `unsubscribed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// Taken by the transport: the status of a message just sent.
    Accepted,
    /// Not delivered yet: the transport tries again.
    Deferred,
    /// In the recipient's mailbox.
    Delivered,
    /// Opened, where the message is tracked.
    Opened,
    /// A link clicked, where the message is tracked.
    Clicked,
    /// Not delivered, for good.
    Failed,
    /// Marked as spam by the recipient.
    Complained,
    /// The recipient asked for no more.
    Unsubscribed,
}

impl EventKind {
    /// Its name, as `zeste_mail`'s `status` holds it: `delivered`.
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Accepted => "accepted",
            EventKind::Deferred => "deferred",
            EventKind::Delivered => "delivered",
            EventKind::Opened => "opened",
            EventKind::Clicked => "clicked",
            EventKind::Failed => "failed",
            EventKind::Complained => "complained",
            EventKind::Unsubscribed => "unsubscribed",
        }
    }

    /// A later status replaces an earlier one, not the other way round
    /// (an `opened` that arrives before `delivered` stays).
    pub(super) fn rank(self) -> i32 {
        match self {
            EventKind::Accepted => 0,
            EventKind::Deferred => 1,
            EventKind::Delivered => 2,
            EventKind::Opened => 3,
            EventKind::Clicked => 4,
            EventKind::Failed => 5,
            EventKind::Complained | EventKind::Unsubscribed => 6,
        }
    }
}

/// Where the messages sent and their events go.
pub trait Sink: Send + Sync + 'static {
    /// A message the transport took, with its id there: called by
    /// [`Mailer::send`](super::Mailer::send) once sent.
    fn sent<'a>(
        &'a self,
        db: &'a Db,
        message: &'a Message,
        sent: &'a Sent,
    ) -> BoxFuture<'a, Result<(), String>>;
    /// An event of a message sent: called for each event a webhook reads.
    fn event<'a>(&'a self, db: &'a Db, event: &'a Event) -> BoxFuture<'a, Result<(), String>>;
}
