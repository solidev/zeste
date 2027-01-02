//! Sign-up: `POST {prefix}/register` checks the name, the address and the
//! password (the plugin's, never the input's), creates the account
//! inactive by the application's input, and mails the token that
//! activates it at `activate/process`.

use crate::messages::AuthMsg;
use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use zeste::api::throttle::Verdict;
use zeste::api::{Answer, ApiError, Ctx, RouteCall};
use zeste::mail::Mailer;
use zeste::prelude::*;
use zeste::query::UserKey;

use super::internal;
use crate::links::Kind;
use crate::register::Registration;
use crate::users::{django_now, state, taken, user_by_id};
use crate::{AuthUser, Routes, commands, tokens};

/// The messages of each field refused, by its name.
type Errors = BTreeMap<String, Vec<zeste::api::Message>>;

/// Why a sign-up is not made.
pub(crate) enum Refused {
    /// The limit on attempts.
    Limited(Verdict),
    /// Its fields, or a failure.
    Error(ApiError),
}

impl<E: Into<ApiError>> From<E> for Refused {
    fn from(error: E) -> Refused {
        Refused::Error(error.into())
    }
}

impl<U: AuthUser> Routes<U> {
    /// `POST {prefix}/register`, with
    /// [`Auth::registration`](crate::Auth::registration): an account to
    /// confirm, and the mail that does.
    pub(super) async fn register(&self, call: RouteCall) -> Answer {
        let refused = |error| Answer::error_in(&error, &crate::lang::current());
        // Cookies or a token refused are nobody's: signing up needs none.
        let ctx = match call.state.ctx_of(&call.request).await {
            Err(ApiError::Unauthorized) => call.state.ctx(None).await,
            entered => entered,
        };
        let ctx = match ctx {
            Ok(ctx) => ctx,
            Err(error) => return refused(error),
        };
        // A page's form as well as JSON.
        let (ctx, body) = match crate::browser::is_form(&call.request) {
            true => (
                ctx.reading_a_form(),
                Ok(zeste::api::form_body::urlencoded(&call.request.body)),
            ),
            false => (ctx, zeste::api::resource::json_body(&call.request.body)),
        };
        let body = match body {
            Ok(body) => body,
            Err(error) => return refused(error),
        };
        match self.sign_up(ctx, body).await {
            Ok(_) => Answer::value(201, &json!({ "detail": AuthMsg::VerificationSent.now() })),
            Err(Refused::Limited(verdict)) => verdict.answer_in(&crate::lang::current()),
            Err(Refused::Error(ApiError::Internal(why))) => internal(why),
            Err(Refused::Error(error)) => refused(error),
        }
    }

    /// Signs up by `body` (the application's input and a password): the
    /// new account's key, its mail sent. What `POST {prefix}/register`
    /// does, and a page's own form (`pages.rs`).
    pub(crate) async fn sign_up(&self, ctx: Ctx, body: Value) -> Result<UserKey, Refused> {
        let registration = self.config.registration.as_ref();
        let registration = registration.ok_or(ApiError::NotFound)?;
        let Value::Object(mut body) = body else {
            return Err(ApiError::BadRequest(zeste::api::Msg::JsonObject.into()).into());
        };
        let mailer = ctx.service::<Mailer>().cloned().ok_or_else(|| {
            ApiError::Internal("no mailer: the application has no zeste::mail::Mailer".into())
        })?;
        let login = U::LOGIN.first().copied().unwrap_or("username");
        let (username, email) = (text(&body, login), text(&body, U::EMAIL.unwrap_or("email")));
        // Limited as the other mails: per name and per address.
        let key = |name: &Option<String>| Some(format!("m:{}", name.as_ref()?.to_lowercase()));
        self.count(ctx.service(), [key(&username), key(&email)])
            .await
            .map_err(Refused::Limited)?;
        // The password is the plugin's: never the input's.
        let password = body
            .remove("password")
            .and_then(|v| v.as_str().map(str::to_owned));
        let errors = self
            .refusals(&ctx, password.as_deref(), &username, &email)
            .await?;
        let body = Value::Object(body);
        if !errors.is_empty() {
            return Err(with_inputs(registration, ctx, body, errors).await.into());
        }
        let (Some(password), Some(email)) = (password, email) else {
            let why = "a sign-up without its password or address";
            return Err(ApiError::Internal(why.into()).into());
        };
        let db = ctx.db.clone();
        let id = self.create(registration, ctx, body, password).await?;
        self.mail_activation(&db, &mailer, id, &email).await?;
        Ok(id)
    }

    /// What the plugin refuses of a sign-up, by field: the password
    /// (missing or too short), the address (missing: the token is mailed
    /// to it), a name or an address taken.
    async fn refusals(
        &self,
        ctx: &Ctx,
        password: Option<&str>,
        username: &Option<String>,
        email: &Option<String>,
    ) -> Result<Errors, ApiError> {
        let login = U::LOGIN.first().copied().unwrap_or("username");
        let email_field = U::EMAIL.unwrap_or("email");
        let mut errors = Errors::new();
        match password {
            Some(password) if !password.is_empty() => {
                if let Some(why) = commands::too_short(self.config.min_password, password) {
                    errors.insert("password".to_owned(), vec![why.into()]);
                }
            }
            _ => {
                errors.insert(
                    "password".to_owned(),
                    vec![zeste::api::Msg::Required.into()],
                );
            }
        }
        // An address to mail the token to.
        if email.is_none() {
            errors.insert(
                email_field.to_owned(),
                vec![zeste::api::Msg::Required.into()],
            );
        }
        // Taken, said (the application's choice: clearer than silence for
        // someone signing up twice).
        for (field, column, value, message) in [
            (login, Some(login), username, AuthMsg::UsernameTaken),
            (email_field, U::EMAIL, email, AuthMsg::EmailTaken),
        ] {
            let Some(value) = value else { continue };
            if taken::<U>(&ctx.db, column, value, None).await? {
                errors.insert(field.to_owned(), vec![message.into()]);
            }
        }
        Ok(errors)
    }

    /// Creates the account by the application's input, in a transaction:
    /// its key. The password is hashed off the async threads.
    async fn create(
        &self,
        registration: &Registration,
        ctx: Ctx,
        body: Value,
        password: String,
    ) -> Result<UserKey, ApiError> {
        let hash = self.hashed(password).await?;
        let tx = ctx.db.begin().await?;
        let id = (registration.create)(ctx.with_db(tx.db().clone()), body, hash).await?;
        tx.commit()
            .await
            .map_err(zeste::api::resource::write_error)?;
        Ok(id)
    }

    /// Mails the new account `id` the token that activates it.
    async fn mail_activation(
        &self,
        db: &Db,
        mailer: &Mailer,
        id: UserKey,
        email: &str,
    ) -> Result<(), ApiError> {
        let user = user_by_id::<U>(db, id).await?.ok_or(ApiError::NotFound)?;
        let token = tokens::reset_token(state(&user), django_now(), &self.config.secret);
        let context = self.context(&user, Kind::Register, ("token", &token));
        self.mail(db, mailer, Kind::Register, email, &context).await
    }
}

/// A field of the body, trimmed; none when empty.
fn text(body: &Map<String, Value>, field: &str) -> Option<String> {
    body.get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

/// The plugin's refusals, with the input's own errors (a field the plugin
/// did not refuse), all together in one `400`.
async fn with_inputs(
    registration: &Registration,
    ctx: Ctx,
    body: Value,
    mut errors: Errors,
) -> ApiError {
    match (registration.check)(ctx, body).await {
        Ok(()) => {}
        Err(ApiError::Validation(more)) => {
            for (field, messages) in more.into_map() {
                errors
                    .entry(field)
                    .or_insert_with(|| messages.messages().to_vec());
            }
        }
        Err(error) => return error,
    }
    ApiError::Validation(errors.into())
}
