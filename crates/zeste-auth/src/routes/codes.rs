//! Sign-in codes: `POST {prefix}/code` mails a code (kept hashed in
//! `zeste_auth_code`, one per user), `code/token` signs in with it: five
//! attempts, counted before the code is compared, then it is used.

use crate::messages::AuthMsg;
use jiff::Timestamp;
use rand::Rng;
use serde_json::json;
use sha2::{Digest, Sha256};
use zeste::api::{Answer, ApiError, RouteCall};
use zeste::prelude::*;
use zeste::query::UserKeyed;

use super::{body, internal, required};
use crate::links::Kind;
use crate::users::{confirming, is_confirmed, user_by_login};
use crate::{AuthUser, CodeRow, Routes, password};

impl<U: AuthUser> Routes<U> {
    /// `POST {prefix}/code`: `username`; a code mailed to an active user
    /// with an address. The same answer whether the user exists or not.
    pub(super) async fn code(&self, call: RouteCall) -> Answer {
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
            && user.is_active()
            && let Some(email) = user.email().filter(|e| !e.is_empty())
        {
            let code = match self.new_code(db, user.key().user_key()).await {
                Ok(code) => code,
                Err(error) => return internal(error),
            };
            let mut context = self.context(&user, Kind::Code, ("code", &code));
            context["minutes"] = json!(self.config.code_ttl / 60);
            if let Err(error) = self.mail(db, &mailer, Kind::Code, email, &context).await {
                return internal(error);
            }
        }
        Answer::value(200, &json!({ "success": true }))
    }

    /// `POST {prefix}/code/token`: `username`, `code`; the pair of tokens.
    pub(super) async fn code_token(&self, call: RouteCall) -> Answer {
        let body = body(&call.request);
        let (login, code) = match required(&body, &["username", "code"]) {
            Ok(v) => (v[0].to_owned(), v[1].trim().to_owned()),
            Err(answer) => return answer,
        };
        // Limited as a password is, per account and per address.
        let address = call.state.client_address(&call.request);
        let signed = self.by_code(&call, &login, &code);
        self.limited_sign_in(&call.state, &login, address, signed)
            .await
    }

    /// The sign-in of `login` by the mailed `code`, its attempt counted.
    async fn by_code(&self, call: &RouteCall, login: &str, code: &str) -> Answer {
        let db = &call.state.db;
        let wrong = || Answer::value(401, &json!({ "detail": AuthMsg::InvalidCode.now() }));
        let user = match user_by_login::<U>(db, login).await {
            Ok(Some(user)) if user.is_active() => user,
            Ok(_) => return wrong(),
            Err(error) => return internal(error),
        };
        match self.spend_code(db, user.key().user_key(), code).await {
            Ok(true) => {}
            Ok(false) => return wrong(),
            Err(error) => return internal(error),
        }
        if let Err(error) = self.confirmed_by_code(db, &user).await {
            return internal(error);
        }
        self.pair(&call.state, &user, None).await
    }

    /// The address of `user`, who read the code mailed to it, confirmed.
    ///
    /// A password chosen before that is nobody's: whoever signed up with
    /// this address may not be its owner, and could then sign in to the
    /// owner's account. It is replaced by one no one knows (a reset then
    /// gives another). Not when unconfirmed accounts sign in by their
    /// password: it has served.
    async fn confirmed_by_code(&self, db: &Db, user: &U) -> Result<(), ApiError> {
        let id = user.key().user_key();
        if is_confirmed::<U>(db, id).await? {
            return Ok(());
        }
        let Some(mut confirmed) = confirming::<U>(id) else {
            return Ok(());
        };
        if !self.config.unconfirmed && password::usable(user.password_hash()) {
            let unknown = self.unknown_password().await?;
            let column = Prefix::root::<U>().col::<String>(U::PASSWORD);
            confirmed = confirmed.set(column, unknown);
        }
        db.execute(&confirmed).await?;
        Ok(())
    }

    /// The hash of a random password, given to no one: not an unusable
    /// one, which a reset is not mailed to.
    async fn unknown_password(&self) -> Result<String, ApiError> {
        let random: [u8; 32] = rand::rng().random();
        let random: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        self.hashed(random).await
    }

    /// A new code for the user `user`, its hash written: it replaces the
    /// previous one.
    async fn new_code(
        &self,
        db: &Db,
        user: zeste::query::UserKey,
    ) -> Result<String, zeste::db::Error> {
        let digits = self.config.code_length;
        let code: String = {
            let mut rng = rand::rng();
            (0..digits)
                .map(|_| char::from(b'0' + rng.random_range(0..10u8)))
                .collect()
        };
        let now = Timestamp::now();
        db.delete(&Delete::<CodeRow>::new().filter(CodeRow::user_id().eq(user)))
            .await?;
        db.insert(
            &Insert::<CodeRow>::new()
                .value(CodeRow::user_id(), user)
                .value(CodeRow::hash(), code_hash(&self.config.secret, user, &code))
                .value(
                    CodeRow::expires(),
                    now + jiff::SignedDuration::from_secs(self.config.code_ttl),
                )
                .value(CodeRow::attempts(), 0)
                .value(CodeRow::created(), now),
        )
        .await?;
        Ok(code)
    }

    /// Is `code` the user's, still valid? A code is tried five times at
    /// most, and used once: deleted when it is right, or expired.
    async fn spend_code(
        &self,
        db: &Db,
        user: zeste::query::UserKey,
        code: &str,
    ) -> Result<bool, zeste::db::Error> {
        let row = db
            .first(&Query::<CodeRow>::new().filter(CodeRow::user_id().eq(user)))
            .await?;
        let Some(row) = row else {
            return Ok(false);
        };
        if row.expires < Timestamp::now() || row.attempts >= 5 {
            let _ = db
                .delete(&Delete::<CodeRow>::new().filter(CodeRow::id().eq(row.id)))
                .await;
            return Ok(false);
        }
        // The attempt is counted before the code is compared, in one
        // statement: requests sent at once cannot try more than five.
        let counted = db
            .execute(
                &Update::<CodeRow>::new()
                    .set(CodeRow::attempts(), CodeRow::attempts() + 1)
                    .filter(CodeRow::id().eq(row.id))
                    .filter(CodeRow::attempts().lt(5)),
            )
            .await?;
        if counted != 1
            || !password::constant_eq(
                code_hash(&self.config.secret, user, code).as_bytes(),
                row.hash.as_bytes(),
            )
        {
            return Ok(false);
        }
        // Used once.
        db.delete(&Delete::<CodeRow>::new().filter(CodeRow::id().eq(row.id)))
            .await?;
        Ok(true)
    }
}

/// The hash a code is kept as: SHA-256 of the secret, the user and the
/// code, in hex.
fn code_hash(secret: &str, user: zeste::query::UserKey, code: &str) -> String {
    let digest = Sha256::digest(format!("zeste-auth-code|{secret}|{user}|{code}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
