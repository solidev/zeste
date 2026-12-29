//! Sign-up: `POST {prefix}/register` checks the name, the address and the
//! password (the plugin's, never the input's), creates the account
//! inactive by the application's input, and mails the token that
//! activates it at `activate/process`.

use crate::messages::AuthMsg;
use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use zeste::api::{Answer, ApiError, Ctx, RouteCall};

use super::internal;
use crate::links::Kind;
use crate::register::Registration;
use crate::users::{django_now, state, taken, user_by_id};
use crate::{AuthUser, Routes, commands, tokens};

/// The messages of each field refused, by its name.
type Errors = BTreeMap<String, Vec<zeste::api::Message>>;

impl<U: AuthUser> Routes<U> {
    /// `POST {prefix}/register`, with
    /// [`Auth::registration`](crate::Auth::registration): an inactive
    /// account, and the mail that activates it.
    pub(super) async fn register(&self, call: RouteCall) -> Answer {
        let Some(registration) = &self.config.registration else {
            return Answer::error_in(&ApiError::NotFound, &crate::lang::current());
        };
        let ctx = match call.state.ctx_of(&call.request).await {
            Ok(ctx) => ctx,
            Err(error) => return Answer::error_in(&error, &crate::lang::current()),
        };
        let mut body = match object_body(&call) {
            Ok(body) => body,
            Err(answer) => return answer,
        };
        let login = U::LOGIN.first().copied().unwrap_or("username");
        let email_field = U::EMAIL.unwrap_or("email");
        let (username, email) = (text(&body, login), text(&body, email_field));
        // Limited as the other mails: per name and per address.
        for key in [&username, &email].into_iter().flatten() {
            if let Some(refused) = self
                .limited(&call.state, [Some(format!("m:{}", key.to_lowercase()))])
                .await
            {
                return refused;
            }
        }
        // The password is the plugin's: never the input's.
        let password = body
            .remove("password")
            .and_then(|v| v.as_str().map(str::to_owned));
        let errors = match self
            .refusals(&ctx, password.as_deref(), &username, &email)
            .await
        {
            Ok(errors) => errors,
            Err(answer) => return answer,
        };
        let body = Value::Object(body);
        if !errors.is_empty() {
            return refused_with_input(registration, ctx, body, errors).await;
        }
        let (Some(password), Some(email)) = (password, email) else {
            return internal("a sign-up without its password or address");
        };
        let id = match self.create(registration, ctx, body, password).await {
            Ok(id) => id,
            Err(error) => return Answer::error_in(&error, &crate::lang::current()),
        };
        self.mail_activation(&call, id, &email).await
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
    ) -> Result<Errors, Answer> {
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
            match taken::<U>(&ctx.db, column, value, None).await {
                Ok(true) => {
                    errors.insert(field.to_owned(), vec![message.into()]);
                }
                Ok(false) => {}
                Err(error) => return Err(internal(error)),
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
    ) -> Result<zeste::query::UserKey, ApiError> {
        let hashers = self.config.hashers.clone();
        let hash = tokio::task::spawn_blocking(move || hashers.hash(&password))
            .await
            .map_err(|error| ApiError::Internal(format!("hashing the password: {error}")))?
            .map_err(ApiError::Internal)?;
        let tx = ctx.db.begin().await?;
        let id = (registration.create)(ctx.with_db(tx.db().clone()), body, hash).await?;
        tx.commit()
            .await
            .map_err(zeste::api::resource::write_error)?;
        Ok(id)
    }

    /// Mails the new account `id` the token that activates it: the `201`.
    async fn mail_activation(
        &self,
        call: &RouteCall,
        id: zeste::query::UserKey,
        email: &str,
    ) -> Answer {
        let Some(mailer) = Self::mailer(call) else {
            return internal("no mailer: the application has no zeste::mail::Mailer");
        };
        let db = &call.state.db;
        let user = match user_by_id::<U>(db, id).await {
            Ok(Some(user)) => user,
            Ok(None) => return Answer::error_in(&ApiError::NotFound, &crate::lang::current()),
            Err(error) => return internal(error),
        };
        let token = tokens::reset_token(state(&user), django_now(), &self.config.secret);
        let context = self.context(&user, Kind::Register, ("token", &token));
        if let Err(answer) = self
            .mail(db, &mailer, Kind::Register, email, &context)
            .await
        {
            return answer;
        }
        Answer::value(201, &json!({ "detail": AuthMsg::VerificationSent.now() }))
    }
}

/// The body, a JSON object (the application's input reads JSON only).
fn object_body(call: &RouteCall) -> Result<Map<String, Value>, Answer> {
    match zeste::api::resource::json_body(&call.request.body) {
        Ok(Value::Object(body)) => Ok(body),
        Ok(_) => {
            let error = ApiError::BadRequest(zeste::api::Msg::JsonObject.into());
            Err(Answer::error_in(&error, &crate::lang::current()))
        }
        Err(error) => Err(Answer::error_in(&error, &crate::lang::current())),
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
async fn refused_with_input(
    registration: &Registration,
    ctx: Ctx,
    body: Value,
    mut errors: Errors,
) -> Answer {
    match (registration.check)(ctx, body).await {
        Ok(()) => {}
        Err(ApiError::Validation(more)) => {
            for (field, messages) in more.into_map() {
                errors
                    .entry(field)
                    .or_insert_with(|| messages.messages().to_vec());
            }
        }
        Err(error) => return Answer::error_in(&error, &crate::lang::current()),
    }
    Answer::error_in(
        &ApiError::Validation(errors.into()),
        &crate::lang::current(),
    )
}
