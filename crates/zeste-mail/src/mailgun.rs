//! Mailgun's HTTP API (feature `mail-mailgun`).
//!
//! `mailgun://<api key>@<domain>?region=eu&webhook_key=<signing key>`:
//!
//! - messages are sent to `POST /v3/<domain>/messages`, with their tags
//!   (`o:tag`), tracking when asked (`o:tracking`), and the application's
//!   reference as a variable (`v:zeste-reference`), which every event gives
//!   back;
//! - the events come to the mailer's webhook, `/mail/events/mailgun`: give
//!   that address to Mailgun for the events wanted (delivered, opened,
//!   clicked, failed, complained, unsubscribed). Each is checked against
//!   the webhook signing key (an HMAC of its timestamp and token), and
//!   refused when older than 15 minutes.
//!
//! `base=http://…` replaces Mailgun's address, for a test server.

use std::sync::Arc;

use hmac::{Hmac, KeyInit, Mac};
use jiff::Timestamp;
use reqwest::multipart::{Form, Part};
use serde_json::Value;
use sha2::Sha256;

use super::{Event, EventKind, MailError, Message, Sent, Transport, Webhook};
use zeste::api::{BoxFuture, Request};

/// The Mailgun transport: see the [module](self).
pub struct Mailgun {
    client: reqwest::Client,
    base: String,
    domain: String,
    key: String,
    webhook_key: Option<String>,
}

impl Mailgun {
    /// Mailgun's US region, for `domain`, with its API key; no webhook
    /// signing key (no event taken).
    pub fn new(api_key: &str, domain: &str) -> Mailgun {
        Mailgun {
            client: reqwest::Client::new(),
            base: "https://api.mailgun.net".to_owned(),
            domain: domain.to_owned(),
            key: api_key.to_owned(),
            webhook_key: None,
        }
    }

    /// Mailgun's EU region.
    pub fn eu(mut self) -> Mailgun {
        self.base = "https://api.eu.mailgun.net".to_owned();
        self
    }

    /// Another address for the API: a test server.
    pub fn base(mut self, base: &str) -> Mailgun {
        self.base = base.trim_end_matches('/').to_owned();
        self
    }

    /// The webhook signing key: without it, no event is taken.
    pub fn webhook_key(mut self, key: &str) -> Mailgun {
        self.webhook_key = Some(key.to_owned());
        self
    }

    /// `mailgun://<api key>@<domain>?region=eu&webhook_key=…&base=…`.
    pub fn from_url(url: &str) -> Result<Mailgun, String> {
        let rest = url
            .strip_prefix("mailgun://")
            .ok_or("expected mailgun://")?;
        let (target, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (key, domain) = target
            .rsplit_once('@')
            .ok_or("mailgun://<api key>@<domain>")?;
        let mut mailgun = Mailgun::new(key, domain);
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            match pair.split_once('=') {
                Some(("region", "eu")) => mailgun = mailgun.eu(),
                Some(("region", "us")) => {}
                Some(("webhook_key", key)) => mailgun = mailgun.webhook_key(key),
                Some(("base", base)) => mailgun = mailgun.base(base),
                _ => return Err(format!("mailgun://…?{pair}: unknown")),
            }
        }
        Ok(mailgun)
    }
}

/// Mailgun writes ids `<…@domain>` when it answers, without the brackets
/// in its events.
fn bare(id: &str) -> String {
    id.trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .to_owned()
}

impl Transport for Mailgun {
    fn name(&self) -> &'static str {
        "mailgun"
    }

    fn send<'a>(&'a self, message: &'a Message) -> BoxFuture<'a, Result<Sent, MailError>> {
        Box::pin(async move {
            let response = self
                .client
                .post(format!("{}/v3/{}/messages", self.base, self.domain))
                .basic_auth("api", Some(&self.key))
                .multipart(form(message)?)
                .send()
                .await
                .map_err(|e| MailError::Temporary(e.to_string()))?;
            answered(response).await
        })
    }

    fn check(&self) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async move {
            let response = self
                .client
                .get(format!("{}/v3/domains/{}", self.base, self.domain))
                .basic_auth("api", Some(&self.key))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            match response.status().is_success() {
                true => Ok(Some(self.domain.clone())),
                false => Err(format!("Mailgun answered {}", response.status())),
            }
        })
    }

    fn webhook(&self) -> Option<Arc<dyn Webhook>> {
        Some(Arc::new(Events {
            key: self.webhook_key.clone(),
        }))
    }
}

/// The form of `POST /v3/<domain>/messages`: the message, its tags,
/// tracking, the application's reference and the attachments.
fn form(message: &Message) -> Result<Form, MailError> {
    let from = message
        .from
        .clone()
        .ok_or_else(|| MailError::Invalid("a message has a sender".to_owned()))?;
    let mut form = Form::new()
        .text("from", from)
        .text("subject", message.subject.clone())
        .text("text", message.text.clone());
    for (field, list) in [
        ("to", &message.to),
        ("cc", &message.cc),
        ("bcc", &message.bcc),
    ] {
        for address in list {
            form = form.text(field, address.clone());
        }
    }
    if let Some(html) = &message.html {
        form = form.text("html", html.clone());
    }
    if let Some(reply_to) = &message.reply_to {
        form = form.text("h:Reply-To", reply_to.clone());
    }
    for (name, value) in &message.headers {
        form = form.text(format!("h:{name}"), value.clone());
    }
    for tag in &message.tags {
        form = form.text("o:tag", tag.clone());
    }
    form = form.text("o:tracking", if message.track { "yes" } else { "no" });
    if let Some(reference) = &message.reference {
        form = form.text("v:zeste-reference", reference.clone());
    }
    for attachment in &message.attachments {
        let part = Part::bytes(attachment.bytes.clone())
            .file_name(attachment.name.clone())
            .mime_str(&attachment.content_type)
            .map_err(|e| MailError::Invalid(e.to_string()))?;
        form = form.part("attachment", part);
    }
    Ok(form)
}

/// What Mailgun's answer says: the message's id, or why it was not taken
/// (for now on a 429 or a 5xx, for good otherwise).
async fn answered(response: reqwest::Response) -> Result<Sent, MailError> {
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(Sent {
            id: body["id"].as_str().map(bare),
        });
    }
    let why = format!(
        "Mailgun answered {status}: {}",
        body["message"].as_str().unwrap_or("")
    );
    match status.as_u16() {
        429 | 500..=599 => Err(MailError::Temporary(why)),
        _ => Err(MailError::Permanent(why)),
    }
}

/// Mailgun's webhook: one event per request.
struct Events {
    key: Option<String>,
}

/// The signature Mailgun gives an event: for a test that posts one.
#[allow(clippy::expect_used, reason = "HMAC takes a key of any length")]
pub fn signature(key: &str, timestamp: &str, token: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("any key");
    mac.update(timestamp.as_bytes());
    mac.update(token.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Is `signature` Mailgun's for this timestamp and token?
pub fn signed(key: &str, timestamp: &str, token: &str, signature: &str) -> bool {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key.as_bytes()) else {
        return false;
    };
    mac.update(timestamp.as_bytes());
    mac.update(token.as_bytes());
    let Some(expected) = (0..signature.len())
        .step_by(2)
        .map(|i| {
            signature
                .get(i..i + 2)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        })
        .collect::<Option<Vec<u8>>>()
    else {
        return false;
    };
    mac.verify_slice(&expected).is_ok()
}

impl Webhook for Events {
    fn name(&self) -> &'static str {
        "mailgun"
    }

    fn read(&self, request: &Request) -> Result<Vec<Event>, String> {
        let key = self
            .key
            .as_deref()
            .ok_or("no webhook signing key: events refused")?;
        let body: Value = serde_json::from_slice(&request.body).map_err(|e| e.to_string())?;
        checked(key, &body["signature"])?;
        let data = &body["event-data"];
        // Another kind (`stored`): nothing to record.
        let Some(kind) = kind(data) else {
            return Ok(Vec::new());
        };
        let message = data["message"]["headers"]["message-id"]
            .as_str()
            .map(bare)
            .ok_or("an event without its message's id")?;
        let at = data["timestamp"]
            .as_f64()
            .and_then(|t| Timestamp::from_microsecond((t * 1e6) as i64).ok())
            .unwrap_or_else(Timestamp::now);
        let detail = data["url"]
            .as_str()
            .or_else(|| data["delivery-status"]["message"].as_str())
            .or_else(|| data["delivery-status"]["description"].as_str())
            .or_else(|| data["reason"].as_str())
            .filter(|d| !d.is_empty())
            .map(str::to_owned);
        Ok(vec![Event {
            message,
            reference: data["user-variables"]["zeste-reference"]
                .as_str()
                .map(str::to_owned),
            kind,
            at,
            detail,
        }])
    }
}

/// Is an event's `signature` (its timestamp, token and signature) Mailgun's,
/// and of the last 15 minutes?
fn checked(key: &str, signature: &Value) -> Result<(), String> {
    let field = |name: &str| signature[name].as_str().unwrap_or("").to_owned();
    let (timestamp, token, sig) = (field("timestamp"), field("token"), field("signature"));
    if !signed(key, &timestamp, &token, &sig) {
        return Err("a signature that is not Mailgun's".to_owned());
    }
    let sent: i64 = timestamp
        .parse()
        .map_err(|_| "a timestamp that is not one")?;
    if (Timestamp::now().as_second() - sent).abs() > 15 * 60 {
        return Err("a signature older than 15 minutes".to_owned());
    }
    Ok(())
}

/// The kind of a Mailgun event, `None` for one zeste does not record.
fn kind(data: &Value) -> Option<EventKind> {
    let kind = match (
        data["event"].as_str().unwrap_or(""),
        data["severity"].as_str(),
    ) {
        ("accepted", _) => EventKind::Accepted,
        ("delivered", _) => EventKind::Delivered,
        ("opened", _) => EventKind::Opened,
        ("clicked", _) => EventKind::Clicked,
        ("failed", Some("temporary")) => EventKind::Deferred,
        ("failed", _) | ("rejected", _) => EventKind::Failed,
        ("complained", _) => EventKind::Complained,
        ("unsubscribed", _) => EventKind::Unsubscribed,
        _ => return None,
    };
    Some(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        // HMAC-SHA256 of timestamp + token, keyed by the signing key, in hex.
        let mut mac = Hmac::<Sha256>::new_from_slice(b"key-123").unwrap();
        mac.update(b"1700000000");
        mac.update(b"tok");
        let hex: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(signed("key-123", "1700000000", "tok", &hex));
        assert!(!signed("key-124", "1700000000", "tok", &hex));
        assert!(!signed("key-123", "1700000001", "tok", &hex));
        assert!(!signed("key-123", "1700000000", "tok", "zz"));
    }

    #[test]
    fn urls() {
        let m = Mailgun::from_url("mailgun://k-1@mg.example.org?region=eu&webhook_key=w").unwrap();
        assert_eq!(
            (m.key.as_str(), m.domain.as_str(), m.base.as_str()),
            ("k-1", "mg.example.org", "https://api.eu.mailgun.net")
        );
        assert_eq!(m.webhook_key.as_deref(), Some("w"));
        assert!(Mailgun::from_url("mailgun://mg.example.org").is_err());
        assert_eq!(bare("<2026.abc@mg.example.org>"), "2026.abc@mg.example.org");
    }
}
