//! The table `zeste_mail`, one [`MailRow`] per message sent with its last
//! status, its migrations' domain, the sink that writes it
//! ([`TableSink`](super::TableSink), the mailer's by default), and
//! [`prune`], which `mail-prune` calls.

use jiff::{SignedDuration, Timestamp};

use super::{Event, EventKind, Message, Sent, Sink, TableSink};
use zeste::api::BoxFuture;
use zeste::db::Db;
use zeste::migrations::Domain;
use zeste::prelude::{Insert, Model, Update};

/// A row of `zeste_mail`: a message sent, and its last status. Its bodies
/// are not kept: they may hold sign-in codes.
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_mail")]
pub struct MailRow {
    /// The row's id.
    pub id: i64,
    /// When the transport took it.
    #[column(index)]
    pub sent_at: Timestamp,
    /// The transport's name (`smtp`, `mailgun`…).
    #[column(max_length = 50)]
    pub transport: String,
    /// The transport's id.
    #[column(max_length = 255, index)]
    pub message_id: Option<String>,
    /// The application's key ([`Message::reference`](super::Message::reference)).
    #[column(max_length = 255, index)]
    pub reference: Option<String>,
    /// The sender.
    #[column(max_length = 255)]
    pub sender: String,
    /// Every recipient: `to`, `cc`, `bcc`.
    #[column(max_length = 255)]
    pub recipients: Vec<String>,
    /// The subject, cut at 998 characters.
    #[column(max_length = 998)]
    pub subject: String,
    /// The message's tags.
    #[column(max_length = 100)]
    pub tags: Vec<String>,
    /// The last status, an [`EventKind`] by its name (`delivered`).
    #[column(max_length = 20)]
    pub status: String,
    /// The status's rank: a later status replaces an earlier one, not the
    /// other way round.
    pub status_rank: i32,
    /// When the status was given.
    pub status_at: Timestamp,
    /// The last event's detail: the error, the link clicked.
    pub detail: Option<String>,
    /// When it was delivered, the last time.
    pub delivered_at: Option<Timestamp>,
    /// When it was opened, the last time.
    pub opened_at: Option<Timestamp>,
    /// When a link of it was clicked, the last time.
    pub clicked_at: Option<Timestamp>,
}

/// The domain of `zeste_mail`: its table and migrations.
pub fn migrations() -> Domain {
    Domain::embedded(
        "zeste_mail",
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations/mail"),
        include!("../migrations/mail/embedded.rs"),
        vec![zeste::schema::Table::of::<MailRow>()],
    )
}

impl Sink for TableSink {
    fn sent<'a>(
        &'a self,
        db: &'a Db,
        message: &'a Message,
        sent: &'a Sent,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let now = Timestamp::now();
            let insert = Insert::<MailRow>::new()
                .value(MailRow::sent_at(), now)
                .value(MailRow::transport(), self.transport.to_owned())
                .value(MailRow::message_id(), sent.id.clone())
                .value(MailRow::reference(), message.reference.clone())
                .value(MailRow::sender(), message.from.clone().unwrap_or_default())
                .value(MailRow::recipients(), message.recipients())
                .value(
                    MailRow::subject(),
                    message.subject.chars().take(998).collect::<String>(),
                )
                .value(MailRow::tags(), message.tags.clone())
                .value(MailRow::status(), EventKind::Accepted.as_str().to_owned())
                .value(MailRow::status_rank(), EventKind::Accepted.rank())
                .value(MailRow::status_at(), now);
            db.insert(&insert)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }

    fn event<'a>(&'a self, db: &'a Db, event: &'a Event) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let row = MailRow::message_id().eq(event.message.clone());
            // When it happened, whatever comes after.
            let when = match event.kind {
                EventKind::Delivered => Some(MailRow::delivered_at()),
                EventKind::Opened => Some(MailRow::opened_at()),
                EventKind::Clicked => Some(MailRow::clicked_at()),
                _ => None,
            };
            if let Some(column) = when {
                db.execute(
                    &Update::<MailRow>::new()
                        .set(column, event.at)
                        .filter(row.clone()),
                )
                .await
                .map_err(|e| e.to_string())?;
            }
            let update = Update::<MailRow>::new()
                .set(MailRow::status(), event.kind.as_str().to_owned())
                .set(MailRow::status_rank(), event.kind.rank())
                .set(MailRow::status_at(), event.at)
                .set(MailRow::detail(), event.detail.clone())
                .filter(row & MailRow::status_rank().le(event.kind.rank()));
            db.execute(&update).await.map_err(|e| e.to_string())?;
            Ok(())
        })
    }
}

/// Deletes the rows older than `days`.
pub async fn prune(db: &Db, days: i64) -> Result<u64, zeste::db::Error> {
    let before = Timestamp::now()
        .checked_sub(SignedDuration::from_secs(days.saturating_mul(86_400)))
        // Longer ago than there are dates: nothing is older.
        .unwrap_or(Timestamp::UNIX_EPOCH);
    db.delete(&zeste::prelude::Delete::<MailRow>::new().filter(MailRow::sent_at().lt(before)))
        .await
}
