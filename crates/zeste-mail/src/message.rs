//! A [`Message`] and its builder (`Message::new().to(…).subject(…)`), its
//! [`Attachment`]s, and [`Message::mime`], the MIME message (lettre's) the
//! transports that write one send: [`File`](super::File) and SMTP.

use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Attachment as Part, Mailbox, MultiPart, SinglePart};
use serde::{Deserialize, Serialize};

use super::MailError;

/// A mail to send.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Message {
    /// `Name <address>` or an address; the mailer's sender when none.
    pub from: Option<String>,
    /// The recipients, each `Name <address>` or an address.
    pub to: Vec<String>,
    /// The recipients in copy.
    pub cc: Vec<String>,
    /// The recipients in hidden copy.
    pub bcc: Vec<String>,
    /// Where an answer goes, when not to the sender.
    pub reply_to: Option<String>,
    /// The subject, one line.
    pub subject: String,
    /// The plain text body.
    pub text: String,
    /// The HTML body, sent as the text's alternative.
    pub html: Option<String>,
    /// The files joined.
    pub attachments: Vec<Attachment>,
    /// Headers of the application's own (`List-Unsubscribe`).
    pub headers: Vec<(String, String)>,
    /// For the transport's statistics.
    pub tags: Vec<String>,
    /// Ask for open and click tracking, where the transport does it.
    pub track: bool,
    /// The application's own key, given back with every event.
    pub reference: Option<String>,
}

/// A file joined to a message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    /// Its file name, as the recipient sees it.
    pub name: String,
    /// Its MIME type (`application/pdf`); `text/plain` when unreadable.
    pub content_type: String,
    /// Its content (base64 in JSON: a queued mail's row).
    #[serde(with = "crate::bytes")]
    pub bytes: Vec<u8>,
}

impl Message {
    /// An empty message: no sender (the mailer's then), no recipient.
    pub fn new() -> Message {
        Message::default()
    }

    /// Sets the sender (`Name <address>` or an address); the mailer's
    /// sender by default.
    pub fn from(mut self, from: &str) -> Message {
        self.from = Some(from.to_owned());
        self
    }

    /// Adds a recipient.
    pub fn to(mut self, to: &str) -> Message {
        self.to.push(to.to_owned());
        self
    }

    /// Adds a recipient in copy.
    pub fn cc(mut self, cc: &str) -> Message {
        self.cc.push(cc.to_owned());
        self
    }

    /// Adds a recipient in hidden copy.
    pub fn bcc(mut self, bcc: &str) -> Message {
        self.bcc.push(bcc.to_owned());
        self
    }

    /// Sets where an answer goes (the sender by default).
    pub fn reply_to(mut self, reply_to: &str) -> Message {
        self.reply_to = Some(reply_to.to_owned());
        self
    }

    /// Sets the subject (empty by default).
    pub fn subject(mut self, subject: &str) -> Message {
        self.subject = subject.to_owned();
        self
    }

    /// Sets the plain text body (empty by default).
    pub fn text(mut self, text: &str) -> Message {
        self.text = text.to_owned();
        self
    }

    /// Sets the HTML body, sent as the text's alternative (none by
    /// default).
    pub fn html(mut self, html: &str) -> Message {
        self.html = Some(html.to_owned());
        self
    }

    /// Joins a file: its name, MIME type and content.
    pub fn attach(mut self, name: &str, content_type: &str, bytes: Vec<u8>) -> Message {
        self.attachments.push(Attachment {
            name: name.to_owned(),
            content_type: content_type.to_owned(),
            bytes,
        });
        self
    }

    /// Adds a header of the application's own (`List-Unsubscribe`).
    pub fn header(mut self, name: &str, value: &str) -> Message {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Adds a tag, for the transport's statistics (Mailgun's `o:tag`).
    pub fn tag(mut self, tag: &str) -> Message {
        self.tags.push(tag.to_owned());
        self
    }

    /// Asks for open and click tracking, where the transport does it (off
    /// by default).
    pub fn track(mut self, track: bool) -> Message {
        self.track = track;
        self
    }

    /// Sets the application's own key, given back with every event of the
    /// message (none by default).
    pub fn reference(mut self, reference: &str) -> Message {
        self.reference = Some(reference.to_owned());
        self
    }

    /// Every recipient: `to`, `cc`, `bcc`.
    pub fn recipients(&self) -> Vec<String> {
        self.to
            .iter()
            .chain(&self.cc)
            .chain(&self.bcc)
            .cloned()
            .collect()
    }

    /// As a MIME message (lettre's), for the transports that write one.
    pub fn mime(&self) -> Result<lettre::Message, MailError> {
        let from = self
            .from
            .as_deref()
            .ok_or_else(|| MailError::Invalid("a message has a sender".to_owned()))?;
        let mut builder = lettre::Message::builder()
            .from(mailbox(from)?)
            .subject(&self.subject);
        for to in &self.to {
            builder = builder.to(mailbox(to)?);
        }
        for cc in &self.cc {
            builder = builder.cc(mailbox(cc)?);
        }
        for bcc in &self.bcc {
            builder = builder.bcc(mailbox(bcc)?);
        }
        if let Some(reply_to) = &self.reply_to {
            builder = builder.reply_to(mailbox(reply_to)?);
        }
        let mut message = builder
            .multipart(self.body())
            .map_err(|e| MailError::Invalid(e.to_string()))?;
        for (name, value) in &self.headers {
            let name = HeaderName::new_from_ascii(name.clone())
                .map_err(|_| MailError::Invalid(format!("not a header's name: {name}")))?;
            message
                .headers_mut()
                .insert_raw(HeaderValue::new(name, value.clone()));
        }
        Ok(message)
    }

    /// The MIME body: the text, the HTML as its alternative, and the
    /// attachments around them.
    fn body(&self) -> MultiPart {
        let text = SinglePart::plain(self.text.clone());
        let body = match &self.html {
            Some(html) => MultiPart::alternative()
                .singlepart(text)
                .singlepart(SinglePart::html(html.clone())),
            None => MultiPart::mixed().singlepart(text),
        };
        match self.attachments.is_empty() {
            true => body,
            false => {
                let mut mixed = MultiPart::mixed().multipart(body);
                for attachment in &self.attachments {
                    let kind = ContentType::parse(&attachment.content_type)
                        .unwrap_or(ContentType::TEXT_PLAIN);
                    mixed = mixed.singlepart(
                        Part::new(attachment.name.clone()).body(attachment.bytes.clone(), kind),
                    );
                }
                mixed
            }
        }
    }
}

/// An address (`Name <address>` or an address) as lettre reads it.
fn mailbox(address: &str) -> Result<Mailbox, MailError> {
    address
        .parse()
        .map_err(|e| MailError::Invalid(format!("{address}: {e}")))
}
