//! A token sent by mail: `POST {prefix}/pwreset` and `activate` send one
//! (the same answer whether the user exists or not), `pwreset/process`
//! sets a new password with it, `activate/process` confirms the address
//! (or reactivates the account). The tokens are Django's (`tokens::reset_token`).

use serde_json::json;
use zeste::api::{Answer, ApiError, RouteCall};
use zeste::prelude::*;
use zeste::query::UserKeyed;

use super::{body, internal, required, success};
use crate::links::Kind;
use crate::users::{confirming, django_now, is_confirmed, state, user_by_login};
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
        let mailed = match &user {
            Some(user) => match self.mailed(db, user, kind).await {
                Ok(mailed) => mailed,
                Err(error) => return internal(error),
            },
            None => false,
        };
        if let Some(user) = user.filter(|_| mailed)
            && let Some(email) = user.email().filter(|e| !e.is_empty())
        {
            let token = tokens::reset_token(state(&user), django_now(), &self.config.secret);
            let context = self.context(&user, kind, ("token", &token));
            if let Err(error) = self.mail(db, &mailer, kind, email, &context).await {
                return internal(error);
            }
        }
        Answer::value(200, &json!({ "success": true }))
    }

    /// `POST {prefix}/pwreset/process`: `username`, `token`, `password`;
    /// the new password set (and the address confirmed, or, for a model
    /// without the column, the account active again with activation on),
    /// the user's tokens issued before refused.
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
        if !self.may_reset(&user) || !self.token_valid(&user, &token) {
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

    /// `POST {prefix}/activate/process`: `username`, `token`; the address
    /// confirmed ([`AuthUser::CONFIRMED`]), or, for a model without the
    /// column, the account active again.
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
        let user = match user_by_login::<U>(db, &login).await {
            Ok(Some(user)) => user,
            Ok(None) => return success(false),
            Err(error) => return internal(error),
        };
        if !may_activate(&user) || !self.token_valid(&user, &token) {
            return success(false);
        }
        let id = user.key().user_key();
        let Some(update) = confirming::<U>(id).or_else(|| activating::<U>(id)) else {
            return success(false);
        };
        match db.execute(&update).await {
            Ok(_) => success(true),
            Err(error) => internal(error),
        }
    }

    /// Is `token` the user's reset token, still valid?
    fn token_valid(&self, user: &U, token: &str) -> bool {
        tokens::check_reset_token(
            state(user),
            token,
            &self.config.secret,
            django_now(),
            self.config.reset_timeout,
        )
    }

    /// Whether a mail of `kind` goes to `user`; one that does not is
    /// logged, the answer the same as ever.
    async fn mailed(&self, db: &Db, user: &U, kind: Kind) -> Result<bool, ApiError> {
        let id = user.key().user_key();
        let why = match kind {
            Kind::Reset if self.may_reset(user) => None,
            Kind::Reset if !password::usable(user.password_hash()) => {
                Some("no usable password: `.reset_without_password()` mails it one")
            }
            _ if U::CONFIRMED.is_some() && !user.is_active() => Some("an inactive account"),
            _ if !may_activate(user) => Some("no usable password"),
            _ if U::CONFIRMED.is_some() && is_confirmed::<U>(db, id).await? => {
                Some("an address already confirmed")
            }
            _ => None,
        };
        if let Some(why) = why {
            tracing::info!(target: "zeste::auth", user = %id, why, "a mail not sent");
        }
        Ok(why.is_none())
    }

    /// Whether the password of `user` may be reset: a usable one, as
    /// Django, unless
    /// [`Auth::reset_without_password`](crate::Auth::reset_without_password);
    /// an active account, for a model whose confirmed address is apart (a
    /// blocked one stays so).
    fn may_reset(&self, user: &U) -> bool {
        let usable = self.config.reset_unusable || password::usable(user.password_hash());
        usable && (U::CONFIRMED.is_none() || user.is_active())
    }

    /// A password's hash, made off the async threads.
    pub(super) async fn hashed(&self, password: String) -> Result<String, ApiError> {
        let hashers = self.config.hashers.clone();
        tokio::task::spawn_blocking(move || hashers.hash(&password))
            .await
            .map_err(|error| ApiError::Internal(format!("hashing the password: {error}")))?
            .map_err(ApiError::Internal)
    }

    /// Sets the user `id`'s password, their address confirmed: they read
    /// the mail. For a model without that column, the account is active
    /// again with activation on.
    async fn set_password(
        &self,
        db: &Db,
        id: zeste::query::UserKey,
        new: String,
    ) -> Result<(), ApiError> {
        let hashed = self.hashed(new).await?;
        let root = Prefix::root::<U>();
        let activated = || activating::<U>(id).filter(|_| self.config.parts.activation);
        let update = confirming::<U>(id).or_else(activated).unwrap_or_else(|| {
            let key = root.col::<zeste::query::UserKey>(U::PK);
            Update::<U>::new().filter(key.eq(id))
        });
        db.execute(&update.set(root.col::<String>(U::PASSWORD), hashed))
            .await?;
        Ok(())
    }
}

/// Whether the mailed token of `user` confirms or activates them: an
/// active account, for a model whose confirmed address is apart; else
/// one with a usable password, as Django's reset.
fn may_activate<U: AuthUser>(user: &U) -> bool {
    match U::CONFIRMED {
        Some(_) => user.is_active(),
        None => password::usable(user.password_hash()),
    }
}

/// The update that makes the user `id` active; `None` for a model without
/// the column.
fn activating<U: AuthUser>(id: zeste::query::UserKey) -> Option<Update<U>> {
    let root = Prefix::root::<U>();
    let update = Update::<U>::new().set(root.col::<bool>(U::IS_ACTIVE?), true);
    Some(update.filter(root.col::<zeste::query::UserKey>(U::PK).eq(id)))
}
