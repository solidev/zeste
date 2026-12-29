//! The plugin: [`Mailer`](super::Mailer) installs its variables, the table
//! `zeste_mail` and `mail-prune` (unless a sink replaces them), its health
//! check, the route of its transport's webhook, and itself as the service;
//! and [`SendMail`], the job that sends a queued message (feature `jobs`).

#[cfg(feature = "jobs")]
use serde::{Deserialize, Serialize};
use serde_json::json;

#[cfg(feature = "jobs")]
use super::{MailError, Message};
use super::{Mailer, migrations, prune};
use zeste::api::{Answer, Plugin, Route, Setup};

impl Plugin for Mailer {
    fn install(self, setup: &mut Setup<'_>) {
        setup.variables(&["ZESTE_MAIL_URL", "ZESTE_MAIL_FROM", "ZESTE_MAIL_REDIRECT"]);
        if self.inner.table {
            setup.models(migrations());
            setup.command(
                "mail-prune",
                "delete the rows of zeste_mail older than --days n (90 by default)",
                |cmd: zeste::api::CommandInput| async move {
                    let db = cmd.db()?;
                    let args = cmd.args.clone();

                    let days = match args.as_slice() {
                        [flag, n] if flag == "--days" => {
                            n.parse().map_err(|_| "--days n".to_owned())?
                        }
                        [] => 90,
                        _ => return Err("usage: mail-prune [--days n]".into()),
                    };
                    let deleted = prune(&db, days).await.map_err(|e| e.to_string())?;
                    println!("{deleted} rows deleted");
                    Ok(())
                },
            );
        }
        let transport = self.inner.transport.clone();
        setup.health("mail", move |_| {
            let transport = transport.clone();
            async move { transport.check().await }
        });
        if let Some(webhook) = self.inner.transport.webhook() {
            let mailer = self.clone();
            let path = format!("{}/{}", self.inner.events, webhook.name());
            setup.route(Route::post(&path, move |call| {
                let (mailer, webhook) = (mailer.clone(), webhook.clone());
                async move {
                    match webhook.read(&call.request) {
                        Ok(events) => {
                            mailer.events(&call.state.db, &events).await;
                            Answer::value(200, &json!({ "status": "OK" }))
                        }
                        Err(error) => {
                            tracing::warn!(target: "zeste::mail", webhook = webhook.name(), %error, "an event refused");
                            Answer::value(406, &json!({ "detail": error }))
                        }
                    }
                }
            }));
        }
        // In a test, the console (what `ZESTE_MAIL_URL` unset gives) or a
        // memory becomes a memory the test reads (`t.mail()`); another
        // transport (SMTP, Mailgun: a test of it) is kept.
        setup.on_test(|state| {
            let Some(mailer) = state.services.get::<Mailer>().cloned() else {
                return;
            };
            if matches!(mailer.transport_name(), "console" | "memory") {
                let memory = super::Memory::new();
                let transport = std::sync::Arc::new(memory.clone());
                state.services.insert(mailer.with_transport(transport));
                state.services.insert(super::testing::Outbox(memory));
            }
        });
        setup.service(self);
    }
}

/// The job that sends a queued message: `Jobs::new().mail()`.
#[cfg(feature = "jobs")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendMail(
    /// The message, sent as [`Mailer::send`] sends it.
    pub Message,
);

#[cfg(feature = "jobs")]
impl zeste_jobs::Job for SendMail {
    const NAME: &'static str = "zeste.mail";
    const RETRIES: u32 = 3;
    // A message can hold a sign-in code or a reset link: once sent (or
    // given up), only what the mail log keeps is left.
    const SENSITIVE: bool = true;

    fn redacted(args: &serde_json::Value) -> serde_json::Value {
        serde_json::json!({ "to": args["to"], "subject": args["subject"] })
    }

    async fn run(self, ctx: &zeste_jobs::JobCtx) -> Result<(), zeste_jobs::JobError> {
        let mailer = ctx
            .service::<Mailer>()
            .ok_or_else(|| zeste_jobs::JobError::new("no mailer"))?;
        match mailer.send(&ctx.db, self.0).await {
            Ok(sent) => {
                ctx.note(format!("sent: {}", sent.id.unwrap_or_default()));
                Ok(())
            }
            // Refused for good, or a message that cannot be sent: another
            // attempt would only repeat it.
            Err(e @ (MailError::Permanent(_) | MailError::Invalid(_))) => {
                Err(zeste_jobs::JobError::fatal(e.to_string()))
            }
            Err(e) => Err(zeste_jobs::JobError::new(e.to_string())),
        }
    }
}
