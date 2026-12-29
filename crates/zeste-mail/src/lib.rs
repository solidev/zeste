//! Mail (feature `mail`; SMTP with `mail-smtp`, Mailgun with
//! `mail-mailgun`).
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#mail
//! .with(
//!     zeste::mail::Mailer::from_env()?
//!         .from("The lab <noreply@lab.example>")
//!         .templates_dir(MAILS)?,
//! )
//! ```
//!
//! A [`Message`] goes through a [`Transport`]: [`Console`], [`File`] and
//! [`Memory`] for development and tests, [`Smtp`](smtp::Smtp), [`Mailgun`](mailgun::Mailgun),
//! or one of the application's own. What a transport learns afterwards
//! (delivered, opened, clicked, failed) comes back as [`Event`]s, through
//! the transport's webhook, to a [`Sink`]: by default the plugin's table
//! `zeste_mail`, one row per message with its last status.
//!
//! | | |
//! | --- | --- |
//! | `ZESTE_MAIL_URL` | `console:`, `memory:`, `file:///var/mail/out`, `smtp://user:pass@host:587?tls=required`, `smtps://…`, `mailgun://<api key>@<domain>?region=eu&webhook_key=…`; `console:` when unset |
//! | `ZESTE_MAIL_FROM` | the default sender |
//! | `ZESTE_MAIL_REDIRECT` | every message goes to this address instead: its recipients are told in its subject and in `X-Zeste-Original-To` |
//!
//! Templates are minijinja's (Jinja2's syntax): a name has a `.subject`, a
//! `.txt` and, when the mail has one, an `.html`.
//!
//! [`Mailer`], [`Sent`], [`MailError`] and [`TableSink`] are here; the rest
//! by concern: `message.rs` (a [`Message`], its builder, its MIME form),
//! `transports.rs` (the [`Transport`] trait, the development transports,
//! the one `ZESTE_MAIL_URL` names), `smtp.rs` and `mailgun.rs` (the
//! transports behind a feature), `events.rs` (what a transport tells
//! afterwards, the [`Sink`] it goes to), `table.rs` (`zeste_mail`, the
//! default sink), `mailer.rs` (the mailer's builder, templates, sending),
//! `plugin.rs` (what the mailer installs, the job that sends a queued
//! message).

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

mod bytes;
mod events;
mod mailer;
#[cfg(feature = "mailgun")]
pub mod mailgun;
mod message;
mod plugin;
#[cfg(feature = "smtp")]
pub mod smtp;
mod table;
mod testing;
#[cfg(test)]
mod tests;
mod transports;

pub use events::{Event, EventKind, Sink, Webhook};
pub use mailer::Rendered;
pub use message::{Attachment, Message};
#[cfg(feature = "jobs")]
pub use plugin::SendMail;
pub use table::{MailRow, MailRowColumn, MailRowPath, migrations, prune};
#[cfg(feature = "testing")]
pub use testing::MailTest;
pub use transports::{Console, File, Memory, Transport, transport};

use std::collections::HashMap;
use std::sync::Arc;

/// The mail plugin, and the service that sends: see the [module](self).
#[derive(Clone)]
pub struct Mailer {
    inner: Arc<Inner>,
}

/// What the builder sets, shared by the clones the service holds.
struct Inner {
    transport: Arc<dyn Transport>,
    from: Option<String>,
    redirect: Option<String>,
    templates: HashMap<String, String>,
    sink: Option<Arc<dyn Sink>>,
    table: bool,
    events: String,
}

/// What a transport answers when it took a message.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sent {
    /// Its id at the transport, when it has one: what its events name.
    pub id: Option<String>,
}

/// Why a message was not sent.
#[derive(Debug, Clone, PartialEq)]
pub enum MailError {
    /// The message is wrong: no recipient, an address that is not one.
    Invalid(String),
    /// The transport may take it later: retry.
    Temporary(String),
    /// The transport will not take it.
    Permanent(String),
}

impl std::fmt::Display for MailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MailError::Invalid(e) => write!(f, "invalid message: {e}"),
            MailError::Temporary(e) => write!(f, "not sent, for now: {e}"),
            MailError::Permanent(e) => write!(f, "not sent: {e}"),
        }
    }
}

impl std::error::Error for MailError {}

impl From<MailError> for zeste::api::ApiError {
    fn from(e: MailError) -> Self {
        zeste::api::ApiError::Internal(e.to_string())
    }
}

/// Writes into `zeste_mail`: the mailer's sink unless it is given another
/// ([`Mailer::sink`]) or none ([`Mailer::no_log`]).
pub struct TableSink {
    /// The name of the mailer's transport, written with each message.
    transport: &'static str,
}
