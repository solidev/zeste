//! The [`Mailer`](super::Mailer)'s methods: its builder (a transport, a
//! sender, a redirection, a sink, templates), rendering a template into a
//! [`Rendered`] (minijinja), sending a message and recording it, queueing
//! one through the jobs plugin, and taking a webhook's events.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;

#[cfg(feature = "jobs")]
use super::SendMail;
use super::{
    Event, Inner, MailError, Mailer, Message, Sent, Sink, TableSink, Transport, transport,
};
use zeste::db::Db;

/// A message's subject, text and HTML, rendered from a template.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    /// The subject: the template's first line, trimmed.
    pub subject: String,
    /// The plain text.
    pub text: String,
    /// The HTML, when the template has one (`<name>.html`).
    pub html: Option<String>,
}

impl Mailer {
    /// A mailer sending through `transport`, recording into `zeste_mail`,
    /// with no sender and no template yet.
    pub fn new(transport: impl Transport) -> Mailer {
        Mailer::shared(Arc::new(transport))
    }

    /// The messages sent, when the transport keeps them: `memory:` (or a
    /// [`Memory`](super::Memory) given), for a test reading what an application sent
    /// through `ctx.service::<Mailer>()`. `None` for another transport.
    pub fn outbox(&self) -> Option<Vec<Message>> {
        self.inner.transport.outbox()
    }

    /// The name of its transport (`console`, `memory`, `smtp`…).
    pub fn transport_name(&self) -> &'static str {
        self.inner.transport.name()
    }

    /// The same mailer (its sender, templates, log) sending through
    /// `transport`: what a test's [`Memory`](super::Memory) replaces the application's
    /// with.
    pub fn with_transport(&self, transport: Arc<dyn Transport>) -> Mailer {
        let inner = &self.inner;
        Mailer {
            inner: Arc::new(Inner {
                transport,
                from: inner.from.clone(),
                redirect: inner.redirect.clone(),
                templates: inner.templates.clone(),
                sink: inner.sink.clone(),
                table: inner.table,
                events: inner.events.clone(),
            }),
        }
    }

    /// The same as [`Mailer::new`], with a transport already shared.
    pub fn shared(transport: Arc<dyn Transport>) -> Mailer {
        let name = transport.name();
        Mailer {
            inner: Arc::new(Inner {
                transport,
                from: None,
                redirect: None,
                templates: HashMap::new(),
                sink: Some(Arc::new(TableSink { transport: name })),
                table: true,
                events: "/mail/events".to_owned(),
            }),
        }
    }

    #[allow(
        clippy::expect_used,
        reason = "a mistake of the application's start, said in words at the first run of anything"
    )]
    /// A builder method's change, on the one `Inner` no clone shares yet.
    fn change(mut self, f: impl FnOnce(&mut Inner)) -> Mailer {
        f(Arc::get_mut(&mut self.inner).expect("a Mailer was cloned or installed before this setting: call the builder methods first, then clone it or give it to the application"));
        self
    }

    /// From `ZESTE_MAIL_URL`, `ZESTE_MAIL_FROM` and `ZESTE_MAIL_REDIRECT`: see
    /// the [module](super).
    pub fn from_env() -> Result<Mailer, String> {
        // A variable set to nothing is one not set (`zeste::db::settings`).
        let var = zeste::db::settings::text;
        let url = var("ZESTE_MAIL_URL").unwrap_or_else(|| "console:".to_owned());
        let mut mailer = Mailer::shared(transport(&url)?);
        if let Some(from) = var("ZESTE_MAIL_FROM") {
            mailer = mailer.from(&from);
        }
        if let Some(to) = var("ZESTE_MAIL_REDIRECT") {
            mailer = mailer.redirect(&to);
        }
        Ok(mailer)
    }

    /// The default sender.
    pub fn from(self, from: &str) -> Mailer {
        let from = from.to_owned();
        self.change(|inner| inner.from = Some(from))
    }

    /// Every message to this address instead: outside production.
    pub fn redirect(self, to: &str) -> Mailer {
        let to = to.to_owned();
        self.change(|inner| inner.redirect = Some(to))
    }

    /// The sent messages and their events go to `sink` instead of
    /// `zeste_mail`, which is then not created.
    pub fn sink(self, sink: impl Sink) -> Mailer {
        self.change(|inner| {
            inner.sink = Some(Arc::new(sink));
            inner.table = false;
        })
    }

    /// Nothing is recorded.
    pub fn no_log(self) -> Mailer {
        self.change(|inner| {
            inner.sink = None;
            inner.table = false;
        })
    }

    /// Where the transports' webhooks are (`/mail/events` by default).
    pub fn events_path(self, path: &str) -> Mailer {
        let path = format!("/{}", path.trim_matches('/'));
        self.change(|inner| inner.events = path)
    }

    /// A template, by its parts: a subject, a text, an HTML (or none).
    pub fn template(self, name: &str, subject: &str, text: &str, html: Option<&str>) -> Mailer {
        let mut parts = vec![
            (format!("{name}.subject"), subject.to_owned()),
            (format!("{name}.txt"), text.to_owned()),
        ];
        if let Some(html) = html {
            parts.push((format!("{name}.html"), html.to_owned()));
        }
        self.change(|inner| inner.templates.extend(parts))
    }

    /// Every `<name>.subject`, `<name>.txt` and `<name>.html` file of a
    /// folder. A template given before by a plugin is replaced by the
    /// application's of the same name.
    pub fn templates_dir(self, folder: impl AsRef<std::path::Path>) -> Result<Mailer, String> {
        let folder = folder.as_ref();
        let mut parts = Vec::new();
        let entries =
            std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if [".subject", ".txt", ".html"]
                .iter()
                .any(|s| name.ends_with(s))
            {
                let text =
                    std::fs::read_to_string(entry.path()).map_err(|e| format!("{name}: {e}"))?;
                parts.push((name, text));
            }
        }
        Ok(self.change(|inner| inner.templates.extend(parts)))
    }

    /// Renders the template `name`, or, when the application gave none of
    /// that name, `default` (subject, text, HTML): a plugin's own mails,
    /// which an application replaces by naming a template the same.
    pub fn render_or(
        &self,
        name: &str,
        default: (&str, &str, Option<&str>),
        context: impl Serialize,
    ) -> Result<Rendered, MailError> {
        if self.has_template(name) {
            return self.render(name, context);
        }
        let mut templates = HashMap::from([
            (format!("{name}.subject"), default.0.to_owned()),
            (format!("{name}.txt"), default.1.to_owned()),
        ]);
        if let Some(html) = default.2 {
            templates.insert(format!("{name}.html"), html.to_owned());
        }
        render(&templates, name, context)
    }

    /// Has the application (or a plugin) given the template `name`?
    pub fn has_template(&self, name: &str) -> bool {
        self.inner.templates.contains_key(&format!("{name}.txt"))
    }

    /// Renders the template `name` with `context`.
    pub fn render(&self, name: &str, context: impl Serialize) -> Result<Rendered, MailError> {
        render(&self.inner.templates, name, context)
    }

    /// A message from the template `name`: its subject, text and HTML.
    pub fn message(&self, name: &str, context: impl Serialize) -> Result<Message, MailError> {
        let rendered = self.render(name, context)?;
        let mut message = Message::new()
            .subject(&rendered.subject)
            .text(&rendered.text);
        message.html = rendered.html;
        Ok(message)
    }

    /// Sends a message, and records it (`db`: where `zeste_mail` is).
    pub async fn send(&self, db: &Db, message: Message) -> Result<Sent, MailError> {
        let mut message = message;
        if message.from.is_none() {
            message.from = self.inner.from.clone();
        }
        if message.to.is_empty() && message.cc.is_empty() && message.bcc.is_empty() {
            return Err(MailError::Invalid("a message has a recipient".to_owned()));
        }
        if message.from.is_none() {
            return Err(MailError::Invalid(
                "a message has a sender: ZESTE_MAIL_FROM, or Message::from".to_owned(),
            ));
        }
        if let Some(to) = &self.inner.redirect {
            let original = message.recipients().join(", ");
            message.subject = format!("[{original}] {}", message.subject);
            message
                .headers
                .push(("X-Zeste-Original-To".to_owned(), original));
            message.to = vec![to.clone()];
            message.cc.clear();
            message.bcc.clear();
        }
        let transport = self.inner.transport.name();
        let sent = match self.inner.transport.send(&message).await {
            Ok(sent) => sent,
            Err(error) => {
                tracing::warn!(target: "zeste::mail", transport, subject = message.subject, %error, "not sent");
                return Err(error);
            }
        };
        tracing::info!(target: "zeste::mail", transport, id = sent.id.as_deref().unwrap_or(""), to = message.recipients().len(), "sent");
        if let Some(sink) = &self.inner.sink
            && let Err(error) = sink.sent(db, &message, &sent).await
        {
            tracing::warn!(target: "zeste::mail", %error, "the message sent is not recorded");
        }
        Ok(sent)
    }

    /// Queues a message to be sent by a worker, through the jobs plugin
    /// (`Jobs::new().mail()`): in the request's transaction, so that it is
    /// sent only if the write commits, and retried when the transport
    /// fails for now.
    #[cfg(feature = "jobs")]
    pub async fn queue(&self, ctx: &zeste::api::Ctx, message: Message) -> Result<i64, MailError> {
        let jobs = ctx.service::<zeste_jobs::Jobs>().ok_or_else(|| {
            MailError::Invalid("no jobs plugin: Mailer::queue needs zeste::jobs::Jobs".to_owned())
        })?;
        jobs.queue(&ctx.db, SendMail(message))
            .await
            .map_err(|e| MailError::Invalid(e.message))
    }

    /// Takes the events of a transport's webhook.
    pub async fn events(&self, db: &Db, events: &[Event]) {
        let Some(sink) = &self.inner.sink else {
            return;
        };
        for event in events {
            if let Err(error) = sink.event(db, event).await {
                tracing::warn!(target: "zeste::mail", %error, message = event.message, "an event is not recorded");
            }
        }
    }
}

/// Renders the template `name` from `templates` (its `.subject`, `.txt`
/// and `.html` parts) with `context`.
fn render(
    templates: &HashMap<String, String>,
    name: &str,
    context: impl Serialize,
) -> Result<Rendered, MailError> {
    let mut env = minijinja::Environment::new();
    for (part, source) in templates {
        if part.starts_with(&format!("{name}.")) {
            env.add_template_owned(part.clone(), source.clone())
                .map_err(|e| MailError::Invalid(format!("{part}: {e}")))?;
        }
    }
    let context = minijinja::Value::from_serialize(&context);
    let part = |suffix: &str| -> Result<Option<String>, MailError> {
        let id = format!("{name}.{suffix}");
        match env.get_template(&id) {
            Ok(template) => template
                .render(&context)
                .map(Some)
                .map_err(|e| MailError::Invalid(format!("{id}: {e}"))),
            Err(_) => Ok(None),
        }
    };
    let text = part("txt")?.ok_or_else(|| MailError::Invalid(format!("no template {name}.txt")))?;
    let subject = part("subject")?
        .ok_or_else(|| MailError::Invalid(format!("no template {name}.subject")))?;
    Ok(Rendered {
        // One line: a template's trailing newline is not part of it.
        subject: subject.lines().next().unwrap_or("").trim().to_owned(),
        text,
        html: part("html")?,
    })
}
