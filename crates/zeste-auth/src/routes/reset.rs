//! A token sent by mail: `POST {prefix}/pwreset` and `activate` send one
//! (the same answer whether the user exists or not), `pwreset/process`
//! sets a new password with it, `activate/process` reactivates the
//! account. The tokens are Django's (`tokens::reset_token`).

use serde_json::json;
use zeste::api::{Answer, ApiError, RouteCall};
use zeste::prelude::*;
use zeste::query::UserKeyed;

use super::{body, internal, required, success};
use crate::links::Kind;
use crate::users::{django_now, state, user_by_login};
use crate::{AuthUser, Routes, blacklist, commands, password, tokens};

impl<U: AuthUser> Routes<U> {
    /// Sends a mail with a reset or activation token: always the same
    /// answer.
    pub(super) async fn send_token(&self, call: RouteCall, kind: Kind) -> Answer {
        let db = &call.state.db;
        let body = body(&call.request);
        let login = match required(&body, &["username"]) {
            Ok(v) => v[0].to_owned(),
            Err(answer) => return answer,
        };
        if let Some(refused) = self
            .limited(&call.state, [Some(format!("m:{}", login.to_lowercase()))])
            .await
        {
            return refused;
        }
        let Some(mailer) = Self::mailer(&call) else {
            return internal("no mailer: the application has no zeste::mail::Mailer");
        };
        let user = match user_by_login::<U>(db, &login).await {
            Ok(user) => user,
            Err(error) => return internal(error),
        };
        if let Some(user) = user
            && password::usable(user.password_hash())
            && let Some(email) = user.email().filter(|e| !e.is_empty())
        {
            let token = tokens::reset_token(state(&user), django_now(), &self.config.secret);
            let context = self.context(&user, kind, ("token", &token));
            if let Err(answer) = self.mail(db, &mailer, kind, email, &context).await {
                return answer;
            }
        }
        Answer::value(200, &json!({ "success": true }))
    }

    /// `POST {prefix}/pwreset/process`: `username`, `token`, `password`;
    /// the new password set (and the account active again, with
    /// activation on), the user's tokens issued before refused.
    pub(super) async fn reset_process(&self, call: RouteCall) -> Answer {
        let db = &call.state.db;
        let body = body(&call.request);
        let (login, token, new) = match required(&body, &["username", "token", "password"]) {
            Ok(v) => (v[0].to_owned(), v[1].to_owned(), v[2].to_owned()),
            Err(answer) => return answer,
        };
        if let Some(refused) = self
            .limited(&call.state, [Some(format!("r:{}", login.to_lowercase()))])
            .await
        {
            return refused;
        }
        if let Some(why) = commands::too_short(self.config.min_password, &new) {
            return Answer::value(400, &json!({ "password": [why] }));
        }
        let user = match user_by_login::<U>(db, &login).await {
            Ok(Some(user)) => user,
            Ok(None) => return success(false),
            Err(error) => return internal(error),
        };
        if !self.token_valid(&user, &token) {
            return success(false);
        }
        let id = user.key().user_key();
        if let Err(error) = self.set_password(db, id, new).await {
            return internal(error);
        }
        // The tokens issued before are refused, as after any change.
        match blacklist::everywhere(db, id, self.config.refresh).await {
            Ok(_) => success(true),
            Err(error) => internal(error),
        }
    }

    /// `POST {prefix}/activate/process`: `username`, `token`; the account
    /// active again.
    pub(super) async fn activate_process(&self, call: RouteCall) -> Answer {
        let db = &call.state.db;
        let body = body(&call.request);
        let (login, token) = match required(&body, &["username", "token"]) {
            Ok(v) => (v[0].to_owned(), v[1].to_owned()),
            Err(answer) => return answer,
        };
        if let Some(refused) = self
            .limited(&call.state, [Some(format!("r:{}", login.to_lowercase()))])
            .await
        {
            return refused;
        }
        let (Some(column), Ok(Some(user))) = (U::IS_ACTIVE, user_by_login::<U>(db, &login).await)
        else {
            return success(false);
        };
        if !self.token_valid(&user, &token) {
            return success(false);
        }
        let root = Prefix::root::<U>();
        let update = Update::<U>::new()
            .set(root.col::<bool>(column), true)
            .filter(
                root.col::<zeste::query::UserKey>(U::PK)
                    .eq(user.key().user_key()),
            );
        match db.execute(&update).await {
            Ok(_) => success(true),
            Err(error) => internal(error),
        }
    }

    /// Is `token` the user's reset token, still valid? Never for a user
    /// without a usable password.
    fn token_valid(&self, user: &U, token: &str) -> bool {
        password::usable(user.password_hash())
            && tokens::check_reset_token(
                state(user),
                token,
                &self.config.secret,
                django_now(),
                self.config.reset_timeout,
            )
    }

    /// Sets the user `id`'s password, hashed off the async threads; with
    /// activation on, the account is active again.
    async fn set_password(
        &self,
        db: &Db,
        id: zeste::query::UserKey,
        new: String,
    ) -> Result<(), ApiError> {
        let hashers = self.config.hashers.clone();
        let hashed = tokio::task::spawn_blocking(move || hashers.hash(&new))
            .await
            .map_err(|error| ApiError::Internal(format!("hashing the password: {error}")))?
            .map_err(ApiError::Internal)?;
        let root = Prefix::root::<U>();
        let mut update = Update::<U>::new().set(root.col::<String>(U::PASSWORD), hashed);
        if self.config.parts.activation
            && let Some(column) = U::IS_ACTIVE
        {
            update = update.set(root.col::<bool>(column), true);
        }
        db.execute(&update.filter(root.col::<zeste::query::UserKey>(U::PK).eq(id)))
            .await?;
        Ok(())
    }
}
