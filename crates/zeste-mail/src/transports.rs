//! What carries a message: the [`Transport`] trait, the transports for
//! development and tests ([`Console`], [`File`], [`Memory`]), and
//! [`transport`], the one `ZESTE_MAIL_URL` names (SMTP and Mailgun are in
//! `smtp.rs` and `mailgun.rs`, behind their features).

use std::sync::{Arc, Mutex};
use zeste::db::locks::Held as _;

use jiff::Timestamp;

#[cfg(feature = "mailgun")]
use super::mailgun;
#[cfg(feature = "smtp")]
use super::smtp;
use super::{MailError, Message, Sent, Webhook};
use zeste::api::BoxFuture;

/// What carries a message.
pub trait Transport: Send + Sync + 'static {
    /// For the logs and the health check.
    fn name(&self) -> &'static str;
    /// Sends `message`, its sender and recipients already set: called by
    /// [`Mailer::send`](super::Mailer::send).
    fn send<'a>(&'a self, message: &'a Message) -> BoxFuture<'a, Result<Sent, MailError>>;
    /// Does it answer? For `/ready`.
    fn check(&self) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async { Ok(None) })
    }
    /// The webhook its events come in by, if it has one.
    fn webhook(&self) -> Option<Arc<dyn Webhook>> {
        None
    }
    /// The messages it kept, for a transport that keeps them ([`Memory`]).
    fn outbox(&self) -> Option<Vec<Message>> {
        None
    }
}

/// Writes each message to the log (`zeste::mail`, info), body included: for
/// development only.
pub struct Console;

impl Transport for Console {
    fn name(&self) -> &'static str {
        "console"
    }

    fn send<'a>(&'a self, message: &'a Message) -> BoxFuture<'a, Result<Sent, MailError>> {
        Box::pin(async move {
            tracing::info!(
                target: "zeste::mail",
                from = message.from.as_deref().unwrap_or(""),
                to = message.recipients().join(", "),
                subject = message.subject,
                "\n{}",
                message.text
            );
            Ok(Sent::default())
        })
    }
}

/// Writes each message as an `.eml` file into a folder.
pub struct File {
    folder: std::path::PathBuf,
}

impl File {
    /// Writes into `folder`, made when missing.
    pub fn new(folder: impl Into<std::path::PathBuf>) -> Result<File, String> {
        let folder = folder.into();
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        Ok(File { folder })
    }
}

impl Transport for File {
    fn name(&self) -> &'static str {
        "file"
    }

    fn send<'a>(&'a self, message: &'a Message) -> BoxFuture<'a, Result<Sent, MailError>> {
        Box::pin(async move {
            let bytes = message.mime()?.formatted();
            let name = format!(
                "{}-{:08x}.eml",
                Timestamp::now().strftime("%Y%m%dT%H%M%S%.6f"),
                fastrand_u32()
            );
            tokio::fs::write(self.folder.join(&name), bytes)
                .await
                .map_err(|e| MailError::Temporary(e.to_string()))?;
            Ok(Sent { id: Some(name) })
        })
    }

    fn check(&self) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async move {
            match self.folder.is_dir() {
                true => Ok(None),
                false => Err(format!("{} is not a folder", self.folder.display())),
            }
        })
    }
}

/// A number that differs from one call to the next, for a file's name: not
/// a random one for anything else.
fn fastrand_u32() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(Timestamp::now().as_nanosecond() as u128);
    hasher.finish() as u32
}

/// Keeps the messages: what a test reads back.
#[derive(Clone, Default)]
pub struct Memory {
    outbox: Arc<Mutex<Vec<Message>>>,
}

impl Memory {
    /// An empty outbox.
    pub fn new() -> Memory {
        Memory::default()
    }

    /// Every message sent, in order.
    pub fn outbox(&self) -> Vec<Message> {
        self.outbox.held().clone()
    }

    /// Empties the outbox.
    pub fn clear(&self) {
        self.outbox.held().clear();
    }
}

impl Transport for Memory {
    fn name(&self) -> &'static str {
        "memory"
    }

    fn outbox(&self) -> Option<Vec<Message>> {
        Some(Memory::outbox(self))
    }

    fn send<'a>(&'a self, message: &'a Message) -> BoxFuture<'a, Result<Sent, MailError>> {
        Box::pin(async move {
            let mut outbox = self.outbox.held();
            outbox.push(message.clone());
            Ok(Sent {
                id: Some(format!("memory-{}", outbox.len())),
            })
        })
    }
}

/// The transport `ZESTE_MAIL_URL` names.
pub fn transport(url: &str) -> Result<Arc<dyn Transport>, String> {
    if url == "console:" || url.is_empty() {
        return Ok(Arc::new(Console));
    }
    if url == "memory:" {
        return Ok(Arc::new(Memory::new()));
    }
    if let Some(folder) = url.strip_prefix("file://") {
        return Ok(Arc::new(File::new(folder)?));
    }
    if url.starts_with("smtp://") || url.starts_with("smtps://") {
        #[cfg(feature = "smtp")]
        return Ok(Arc::new(smtp::Smtp::from_url(url)?));
        #[cfg(not(feature = "smtp"))]
        return Err("ZESTE_MAIL_URL=smtp://…: zeste is built without mail-smtp".to_owned());
    }
    if url.starts_with("mailgun://") {
        #[cfg(feature = "mailgun")]
        return Ok(Arc::new(mailgun::Mailgun::from_url(url)?));
        #[cfg(not(feature = "mailgun"))]
        return Err("ZESTE_MAIL_URL=mailgun://…: zeste is built without mail-mailgun".to_owned());
    }
    Err(format!(
        "ZESTE_MAIL_URL={url}: expected console:, memory:, file:///folder, smtp://…, smtps://… or mailgun://…"
    ))
}
