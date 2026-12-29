//! SMTP, through lettre (feature `mail-smtp`).

use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use super::{MailError, Message, Sent, Transport};
use zeste::api::BoxFuture;

/// A server that speaks SMTP: `smtp://user:pass@host:587?tls=required`
/// (STARTTLS), `smtps://user:pass@host:465` (TLS from the start),
/// `smtp://host:25` (none, for a local relay). Connections are pooled.
pub struct Smtp {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    host: String,
}

impl Smtp {
    /// lettre's connection URL.
    pub fn from_url(url: &str) -> Result<Smtp, String> {
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(url)
            .map_err(|e| format!("{}: {e}", redacted(url)))?
            .build();
        Ok(Smtp {
            transport,
            host: redacted(url),
        })
    }
}

/// The URL without its credentials, for the logs.
fn redacted(url: &str) -> String {
    match (url.find("://"), url.rfind('@')) {
        (Some(scheme), Some(at)) if at > scheme => {
            format!("{}{}", &url[..scheme + 3], &url[at + 1..])
        }
        _ => url.to_owned(),
    }
}

impl Transport for Smtp {
    fn name(&self) -> &'static str {
        "smtp"
    }

    fn send<'a>(&'a self, message: &'a Message) -> BoxFuture<'a, Result<Sent, MailError>> {
        Box::pin(async move {
            let mime = message.mime()?;
            match self.transport.send(mime).await {
                Ok(response) => Ok(Sent {
                    id: response.message().next().map(str::to_owned),
                }),
                Err(e) if e.is_permanent() => Err(MailError::Permanent(e.to_string())),
                Err(e) => Err(MailError::Temporary(e.to_string())),
            }
        })
    }

    fn check(&self) -> BoxFuture<'_, Result<Option<String>, String>> {
        Box::pin(async move {
            match self.transport.test_connection().await {
                Ok(true) => Ok(Some(self.host.clone())),
                Ok(false) => Err(format!("{}: no answer", self.host)),
                Err(e) => Err(format!("{}: {e}", self.host)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn credentials_are_not_logged() {
        assert_eq!(
            super::redacted("smtp://u:secret@mail.example.org:587"),
            "smtp://mail.example.org:587"
        );
        assert_eq!(
            super::redacted("smtp://localhost:25"),
            "smtp://localhost:25"
        );
    }
}
