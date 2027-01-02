//! The plugin's mails: what each template is given (`context`), sending
//! one (`mail`: the application's template of its name, or the plugin's
//! own, `default`), the application's mailer.

use crate::messages::AuthMsg;
use serde_json::{Value, json};
use zeste::api::{ApiError, RouteCall};
use zeste::mail::Mailer;
use zeste::prelude::*;
use zeste::query::UserKeyed;

use crate::links::Kind;
use crate::{AuthUser, Routes};

impl<U: AuthUser> Routes<U> {
    /// What every mail's template is given: the user, the token or the
    /// code (`secret`), and the link to the front end's page (null
    /// without one).
    pub(super) fn context(&self, user: &U, kind: Kind, secret: (&str, &str)) -> Value {
        let id = user.key().user_key().to_string();
        let email = user.email().unwrap_or("");
        let link = self.config.links.link(
            kind,
            &[
                secret,
                ("username", user.username()),
                ("uid", &id),
                ("email", email),
            ],
        );
        json!({
            "user": { "id": user.key().user_key(), "username": user.username(), "email": user.email() },
            (secret.0): secret.1,
            "link": link,
        })
    }

    /// Sends one of the plugin's mails to `to`: the application's
    /// template of its name, or the plugin's own. A mail that the
    /// transport refuses is logged, not answered.
    pub(super) async fn mail(
        &self,
        db: &Db,
        mailer: &Mailer,
        kind: Kind,
        to: &str,
        context: &Value,
    ) -> Result<(), ApiError> {
        let (template, subject, text) = default::<U>(kind);
        let rendered = mailer
            .render_or(template, (&subject, &text, None), context)
            .map_err(|error| ApiError::Internal(error.to_string()))?;
        let mut message = zeste::mail::Message::new()
            .to(to)
            .subject(&rendered.subject)
            .text(&rendered.text)
            .tag(template);
        message.html = rendered.html;
        if let Err(error) = mailer.send(db, message).await {
            tracing::warn!(target: "zeste::auth", %error, template, "a mail not sent");
        }
        Ok(())
    }

    /// The application's mailer, when it has one (`zeste check` says when a
    /// part that mails has none).
    pub(super) fn mailer(call: &RouteCall) -> Option<Mailer> {
        call.state.services.get::<Mailer>().cloned()
    }
}

/// The plugin's own mail of `kind`, which the application's template of the
/// same name replaces: the template's name, its subject and its text, in
/// the request's language. The texts are zeste-auth's messages
/// ([`AuthMsg`]), their values the template's variables (`{{ code }}`).
fn default<U: AuthUser>(kind: Kind) -> (&'static str, String, String) {
    let var = |name: &str| format!("{{{{ {name} }}}}");
    let open = format!(
        "{{% if link %}}\n{}\n{{% endif %}}",
        AuthMsg::OrOpen { link: var("link") }.now()
    );
    let hello = AuthMsg::Hello {
        username: var("user.username"),
    }
    .now();
    let ignore = AuthMsg::IgnoreIt.now();
    let token = var("token");
    match kind {
        Kind::Code => {
            let code = AuthMsg::CodeIs {
                code: var("code"),
                minutes: var("minutes"),
            }
            .now();
            let subject = AuthMsg::CodeSubject { code: var("code") }.now();
            (
                "auth_code",
                subject,
                format!("{hello}\n\n{code}\n{open}\n{ignore}\n"),
            )
        }
        Kind::Reset => {
            let reset = AuthMsg::ResetToken { token }.now();
            let text = format!("{hello}\n\n{reset}\n{open}\n{ignore}\n");
            ("auth_pwreset", AuthMsg::ResetSubject.now(), text)
        }
        Kind::Activate => {
            let activate = match U::CONFIRMED {
                Some(_) => AuthMsg::ConfirmToken { token }.now(),
                None => AuthMsg::ActivateToken { token }.now(),
            };
            (
                "auth_activate",
                AuthMsg::ActivateSubject.now(),
                format!("{hello}\n\n{activate}\n{open}"),
            )
        }
        Kind::Register => {
            let register = AuthMsg::RegisterToken { token }.now();
            let ignore = AuthMsg::IgnoreSignUp.now();
            let text = format!("{hello}\n\n{register}\n{open}\n{ignore}\n");
            ("auth_register", AuthMsg::RegisterSubject.now(), text)
        }
        Kind::EmailConfirm => {
            let confirm = AuthMsg::EmailToken {
                email: var("new_email"),
                token,
            }
            .now();
            let until = AuthMsg::EmailUntil {
                email: var("user.email"),
            }
            .now();
            let text = format!("{hello}\n\n{confirm}\n{open}\n{until}\n");
            ("auth_email_confirm", AuthMsg::EmailSubject.now(), text)
        }
    }
}
