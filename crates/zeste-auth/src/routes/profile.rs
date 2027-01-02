//! The signed-in user's own account: `GET` and `PATCH {prefix}/me` (the
//! basic identity, or the application's serializer and input), the
//! confirmation of a new address (`email/confirm`), and the change of
//! their password (`password`).

use crate::messages::AuthMsg;
use serde_json::{Value, json};
use zeste::api::{Answer, ApiError, RouteCall};
use zeste::prelude::*;
use zeste::query::UserKeyed;

use super::{body, internal, required};
use crate::links::Kind;
use crate::users::{confirming, store_password, taken, user_by_id};
use crate::{AuthUser, Routes, blacklist, commands, email, me, password};

impl<U: AuthUser> Routes<U> {
    /// `GET {prefix}/me`.
    pub(super) async fn me(&self, call: RouteCall) -> Answer {
        let (ctx, id) = match self.signed_in(&call).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        if let Some(me) = &self.config.me {
            return match (me.read)(ctx, id).await {
                Ok(value) => Answer::value(200, &value),
                Err(error) => Answer::error_in(&error, &crate::lang::current()),
            };
        }
        let user = match user_by_id::<U>(&ctx.db, id).await {
            Ok(Some(user)) => user,
            Ok(None) => return Answer::error_in(&ApiError::NotFound, &crate::lang::current()),
            Err(error) => return internal(error),
        };
        let groups = ctx
            .user
            .as_ref()
            .map(|identity| identity.groups.clone())
            .unwrap_or_default();
        Answer::value(
            200,
            &json!({
                "id": id,
                "username": user.username(),
                "email": user.email(),
                "is_staff": user.is_staff(),
                "is_superuser": user.is_superuser(),
                "groups": groups,
            }),
        )
    }

    /// `PATCH {prefix}/me`, with [`Auth::me`](crate::Auth::me).
    pub(super) async fn me_update(&self, call: RouteCall) -> Answer {
        let Some(me) = &self.config.me else {
            return Answer::error_in(&ApiError::NotFound, &crate::lang::current());
        };
        let (ctx, id) = match self.signed_in(&call).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        let verify = self.config.verify_email.then_some(me::Verify {
            ttl: self.config.reset_timeout,
        });
        // A change of address sends a mail: limited as the others.
        if verify.is_some()
            && let Some(column) = U::EMAIL
            && serde_json::from_slice::<Value>(&call.request.body)
                .is_ok_and(|body| body.get(column).is_some())
            && let Some(refused) = self
                .limited(&call.state, [Some(format!("m:uid:{id}"))])
                .await
        {
            return refused;
        }
        let db = ctx.db.clone();
        let changed = match (me.write)(ctx, id, call.request.body.clone(), verify).await {
            Ok(changed) => changed,
            Err(error) => return Answer::error_in(&error, &crate::lang::current()),
        };
        if let Some((email, token)) = changed.pending {
            let Some(mailer) = Self::mailer(&call) else {
                return internal("no mailer: the application has no zeste::mail::Mailer");
            };
            let user = match user_by_id::<U>(&db, id).await {
                Ok(Some(user)) => user,
                Ok(None) => return Answer::error_in(&ApiError::NotFound, &crate::lang::current()),
                Err(error) => return internal(error),
            };
            let mut context = self.context(&user, Kind::EmailConfirm, ("token", &token));
            context["new_email"] = json!(email);
            if let Err(error) = self
                .mail(&db, &mailer, Kind::EmailConfirm, &email, &context)
                .await
            {
                return internal(error);
            }
        }
        Answer::value(200, &changed.answer)
    }

    /// `POST {prefix}/email/confirm`, with
    /// [`Auth::verify_email`](crate::Auth::verify_email): the address kept
    /// aside becomes the user's.
    pub(super) async fn email_confirm(&self, call: RouteCall) -> Answer {
        let Some(me) = &self.config.me else {
            return Answer::error_in(&ApiError::NotFound, &crate::lang::current());
        };
        let body = body(&call.request);
        let token = match required(&body, &["token"]) {
            Ok(v) => v[0].to_owned(),
            Err(answer) => return answer,
        };
        let address = call.state.client_address(&call.request);
        if let Some(refused) = self
            .limited(&call.state, [address.map(|a| format!("e:{a}"))])
            .await
        {
            return refused;
        }
        let ctx = match call.state.ctx(None).await {
            Ok(ctx) => ctx,
            Err(error) => return Answer::error_in(&error, &crate::lang::current()),
        };
        let confirmed = async {
            let tx = ctx.db.begin().await?;
            let ctx = ctx.with_db(tx.db().clone());
            let Some(pending) = email::take(&ctx.db, &token).await? else {
                return Ok(Err(Answer::value(
                    400,
                    &json!({ "token": [AuthMsg::InvalidToken.now()] }),
                )));
            };
            // Taken since it was asked: refused, and forgotten.
            if taken::<U>(&ctx.db, U::EMAIL, &pending.email, Some(pending.user_id)).await? {
                tx.commit()
                    .await
                    .map_err(zeste::api::resource::write_error)?;
                return Ok(Err(Answer::value(
                    400,
                    &json!({ (U::EMAIL.unwrap_or("email")): [AuthMsg::EmailTaken.now()] }),
                )));
            }
            (me.set_email)(ctx.clone(), pending.user_id, pending.email.clone()).await?;
            if let Some(confirmed) = confirming::<U>(pending.user_id) {
                ctx.db.execute(&confirmed).await?;
            }
            tx.commit()
                .await
                .map_err(zeste::api::resource::write_error)?;
            Ok::<_, ApiError>(Ok(pending.email))
        };
        match confirmed.await {
            Ok(Ok(email)) => Answer::value(200, &json!({ "detail": "ok", "email": email })),
            Ok(Err(answer)) => answer,
            Err(error) => Answer::error_in(&error, &crate::lang::current()),
        }
    }

    /// `POST {prefix}/password`: `old_password`, `new_password`.
    pub(super) async fn password(&self, call: RouteCall) -> Answer {
        let (ctx, id) = match self.signed_in(&call).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        let db = &ctx.db;
        let body = body(&call.request);
        let (old, new) = match required(&body, &["old_password", "new_password"]) {
            Ok(v) => (v[0].to_owned(), v[1].to_owned()),
            Err(answer) => return answer,
        };
        let user = match user_by_id::<U>(db, id).await {
            Ok(Some(user)) => user,
            Ok(None) => return Answer::error_in(&ApiError::Unauthorized, &crate::lang::current()),
            Err(error) => return internal(error),
        };
        // Counted as a sign-in is: guessing the old password is limited.
        let address = call.state.client_address(&call.request);
        let changed = self.change_password(db, &user, old, new);
        self.limited_sign_in(&call.state, user.username(), address, changed)
            .await
    }

    /// The password of `user` changed for `new`, when `old` is theirs;
    /// their other tokens refused, and a new pair.
    async fn change_password(&self, db: &Db, user: &U, old: String, new: String) -> Answer {
        let id = user.key().user_key();
        let stored = user.password_hash().to_owned();
        let hashers = self.config.hashers.clone();
        let right = tokio::task::spawn_blocking(move || {
            password::usable(&stored) && hashers.verify(&old, &stored)
        })
        .await
        .unwrap_or(false);
        if !right {
            return Answer::value(
                400,
                &json!({ "old_password": [AuthMsg::OldPassword.now()] }),
            );
        }
        if let Some(why) = commands::too_short(self.config.min_password, &new) {
            return Answer::value(400, &json!({ "new_password": [why] }));
        }
        if let Err(error) = store_password::<U>(db, id, &new, &self.config.hashers).await {
            return internal(error);
        }
        // Their other tokens refused; this client gets tokens issued after
        // the mark (a second later: a token says its time in seconds).
        let mark = match blacklist::everywhere(db, id, self.config.refresh).await {
            Ok(mark) => mark,
            Err(error) => return internal(error),
        };
        let (refresh, access) = self.tokens(user, None, Some(mark.as_second() + 1));
        Answer::value(
            200,
            &json!({ "detail": AuthMsg::PasswordSaved.now(), "refresh": refresh, "access": access }),
        )
    }
}
