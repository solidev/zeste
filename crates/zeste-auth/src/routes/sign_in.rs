//! Signing in and out with tokens: `POST {prefix}/token` (a password, or
//! the special name of a sign-in by address), `token/refresh` (rotated
//! with `.rotate_refresh()`), `logout` and `logout/all`; and the token
//! pair every sign-in answers (`pair`, also the codes').

use crate::messages::AuthMsg;
use std::net::IpAddr;

use jiff::Timestamp;
use serde_json::{Map, json};
use zeste::api::{Answer, AppState, Identity, RequestLocals, RouteCall};
use zeste::prelude::*;
use zeste::query::UserKeyed;

use super::{body, internal, not_confirmed, refused, required, token_blacklisted, token_invalid};
use crate::network::{in_network, is_private};
use crate::users::{is_confirmed, store_password, user_by_id, user_by_login};
use crate::{AuthUser, Routes, blacklist, password, tokens};

impl<U: AuthUser> Routes<U> {
    /// The token pair of a user, with how they signed in; their
    /// `last_login` set, as written by them (the application's locals:
    /// `Application::locals`).
    pub(super) async fn pair(&self, state: &AppState, user: &U, how: Option<&str>) -> Answer {
        let db = &as_user(state, user);
        let iat = match blacklist::issued_at(db, user.key().user_key()).await {
            Ok(iat) => iat,
            Err(error) => return internal(error),
        };
        let (refresh, access) = self.tokens(user, how, Some(iat));
        if let Some(column) = U::LAST_LOGIN {
            let root = Prefix::root::<U>();
            let update = Update::<U>::new()
                .set(root.col::<Timestamp>(column), Timestamp::now())
                .filter(
                    root.col::<zeste::query::UserKey>(U::PK)
                        .eq(user.key().user_key()),
                );
            if let Err(error) = db.execute(&update).await {
                return internal(error);
            }
        }
        Answer::value(200, &json!({ "refresh": refresh, "access": access }))
    }

    /// A refresh token and an access token of `user`, issued now or at
    /// `iat` (seconds).
    pub(super) fn tokens(&self, user: &U, how: Option<&str>, iat: Option<i64>) -> (String, String) {
        let mut extra = Map::new();
        if user.is_superuser() {
            extra.insert("su".to_owned(), json!("superuser"));
        }
        if let Some(how) = how {
            extra.insert(how.to_owned(), json!(true));
        }
        if let Some(claims) = &self.config.claims {
            claims(user, &mut extra);
        }
        let jwt = &self.config.jwt;
        let iat = iat.unwrap_or_else(|| Timestamp::now().as_second());
        let id = user.key().user_key();
        let refresh = jwt.make_at("refresh", id, iat, self.config.refresh, extra.clone());
        let access = jwt.make_at("access", id, iat, self.config.access, extra);
        (refresh, access)
    }

    /// `POST {prefix}/token`: `username` (or an address) and `password`;
    /// the special name and password of a sign-in by address; the master
    /// password. The pair of tokens, or simplejwt's refusal.
    pub(super) async fn token(&self, call: RouteCall) -> Answer {
        let body = body(&call.request);
        let [login, given] = match required(&body, &["username", "password"]) {
            Ok(v) => [v[0], v[1]],
            Err(answer) => return answer,
        };
        let address = call.state.client_address(&call.request);
        let signed = self.by_password(&call, login, given, address);
        self.limited_sign_in(&call.state, login, address, signed)
            .await
    }

    /// The sign-in of `login` by the password `given`, its attempt
    /// counted.
    async fn by_password(
        &self,
        call: &RouteCall,
        login: &str,
        given: &str,
        address: Option<IpAddr>,
    ) -> Answer {
        let db = &call.state.db;
        // Sign-in by address, when on.
        if (login, given)
            == (
                self.config.by_ip_name.0.as_str(),
                self.config.by_ip_name.1.as_str(),
            )
            && let Some(address) = address
            && let Some(answer) = self.by_address(&call.state, address).await
        {
            return answer;
        }
        let user = match user_by_login::<U>(db, login).await {
            Ok(user) => user,
            Err(error) => return internal(error),
        };
        let Some(user) = user else {
            // Off the async threads, as a real check: a hash blocks for as
            // long as it takes.
            let hashers = self.config.hashers.clone();
            let _ = tokio::task::spawn_blocking(move || hashers.dummy()).await;
            return refused();
        };
        let (right, master) = self.verify(&user, given).await;
        if !(right || master) || !user.is_active() {
            return refused();
        }
        if master {
            tracing::warn!(target: "zeste::auth", master_password = true, user = %user.key().user_key(), "signed in with the master password");
            return self.pair(&call.state, &user, Some("master")).await;
        }
        // Said once the password is right: a stranger learns nothing.
        if !self.config.unconfirmed {
            match is_confirmed::<U>(db, user.key().user_key()).await {
                Ok(true) => {}
                Ok(false) => return not_confirmed(),
                Err(error) => return internal(error),
            }
        }
        self.hash_again(db, &user, given).await;
        self.pair(&call.state, &user, None).await
    }

    /// The sign-in by address of a request from `address`: the user a
    /// network of [`Auth::sign_in_by_ip`](crate::Auth::sign_in_by_ip)
    /// names, when one does; none, and the sign-in goes on as any other,
    /// when none does.
    async fn by_address(&self, state: &AppState, address: IpAddr) -> Option<Answer> {
        let db = &state.db;
        let private = is_private(address);
        let named = self
            .config
            .by_ip
            .iter()
            .find(|(network, bits, _)| in_network(address, *network, *bits))
            .map(|(_, _, username)| username.clone());
        let username = named
            // A private address is a proxy's as often as a client's:
            // refused outside development, as a real Django
            // application does.
            .filter(|_| !private || cfg!(debug_assertions))?;
        Some(match user_by_login::<U>(db, &username).await {
            Ok(Some(user)) if user.is_active() => {
                tracing::warn!(target: "zeste::auth", by_ip = true, %address, user = %user.key().user_key(), "signed in by address");
                self.pair(state, &user, Some("by_ip")).await
            }
            Ok(_) => refused(),
            Err(error) => internal(error),
        })
    }

    /// Is `given` the user's password, or else the master password (not a
    /// superuser's, unless allowed)? Checked off the async threads: a hash
    /// takes a while.
    async fn verify(&self, user: &U, given: &str) -> (bool, bool) {
        let stored = user.password_hash().to_owned();
        let given = given.to_owned();
        let master = self.config.master.clone();
        let for_superusers = self.config.master_for_superusers;
        let superuser = user.is_superuser();
        let hashers = self.config.hashers.clone();
        tokio::task::spawn_blocking(move || {
            let right = password::usable(&stored) && hashers.verify(&given, &stored);
            let master = !right
                && master
                    .is_some_and(|m| (!superuser || for_superusers) && hashers.verify(&given, &m));
            (right, master)
        })
        .await
        .unwrap_or((false, false))
    }

    /// An old hash is made again, by today's writer (an outdated one:
    /// fewer iterations, weaker costs, an old format); not in a test's
    /// pinned transaction, whose users are hashed with a few (a debug build
    /// takes seconds for today's). A failure is logged, the sign-in goes on.
    async fn hash_again(&self, db: &Db, user: &U, given: &str) {
        let hashers = &self.config.hashers;
        if hashers.outdated(user.password_hash()) && !db.is_pinned() {
            let password = given.to_owned();
            if let Err(error) =
                store_password::<U>(db, user.key().user_key(), &password, hashers).await
            {
                tracing::warn!(target: "zeste::auth", %error, "a password not hashed again");
            }
        }
    }

    /// `POST {prefix}/token/refresh`: `refresh`; a new access token, and a new
    /// refresh token with `.rotate_refresh()` (the one sent refused from then
    /// on).
    pub(super) async fn refresh(&self, call: RouteCall) -> Answer {
        let db = &call.state.db;
        let body = body(&call.request);
        let refresh = match required(&body, &["refresh"]) {
            Ok(v) => v[0],
            Err(answer) => return answer,
        };
        let (claims, id) = match self.active_refresh(db, refresh).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        let access = self.access(&claims, id);
        if !self.config.rotate {
            return Answer::value(200, &json!({ "access": access }));
        }
        // Rotated: the token sent is refused from now on; of two requests
        // that send it at once, one gets the new pair.
        match blacklist::add(db, &claims, id).await {
            Ok(true) => {}
            Ok(false) => return token_blacklisted(),
            Err(error) => return internal(error),
        }
        let iat = match blacklist::issued_at(db, id).await {
            Ok(iat) => iat,
            Err(error) => return internal(error),
        };
        let refresh =
            self.config
                .jwt
                .make_at("refresh", id, iat, self.config.refresh, claims.extra);
        Answer::value(200, &json!({ "access": access, "refresh": refresh }))
    }

    /// A new access token by the refresh token `refresh`, which stays as
    /// it is; or the refusal.
    pub(crate) async fn new_access(&self, db: &Db, refresh: &str) -> Result<String, Answer> {
        let (claims, id) = self.active_refresh(db, refresh).await?;
        Ok(self.access(&claims, id))
    }

    /// An access token of the user `id`, its claims a refresh token's.
    fn access(&self, claims: &tokens::Claims, id: zeste::query::UserKey) -> String {
        let extra = claims.extra.clone();
        let life = self.config.access;
        self.config.jwt.make("access", id, life, extra)
    }

    /// The refresh token `token` as [`refresh_token`](Self::refresh_token)
    /// reads it, its user active.
    async fn active_refresh(
        &self,
        db: &Db,
        token: &str,
    ) -> Result<(tokens::Claims, zeste::query::UserKey), Answer> {
        let (claims, id) = self.refresh_token(db, token).await?;
        match user_by_id::<U>(db, id).await {
            Ok(Some(user)) if user.is_active() => Ok((claims, id)),
            Ok(_) => Err(token_invalid()),
            Err(error) => Err(internal(error)),
        }
    }

    /// The claims and the user of a refresh token that is valid and not
    /// signed out; the refusal otherwise (simplejwt's words).
    async fn refresh_token(
        &self,
        db: &Db,
        token: &str,
    ) -> Result<(tokens::Claims, zeste::query::UserKey), Answer> {
        let claims = self
            .config
            .jwt
            .check(token, "refresh")
            .ok_or_else(token_invalid)?;
        let id = zeste::query::UserKey::parse(&claims.user_id).ok_or_else(token_invalid)?;
        match blacklist::refused(db, &claims, id).await {
            Ok(false) => Ok((claims, id)),
            Ok(true) => Err(token_blacklisted()),
            Err(error) => Err(internal(error)),
        }
    }

    /// `POST {prefix}/logout`: `refresh`, refused from now on.
    pub(super) async fn logout(&self, call: RouteCall) -> Answer {
        let db = &call.state.db;
        let body = body(&call.request);
        let refresh = match required(&body, &["refresh"]) {
            Ok(v) => v[0],
            Err(answer) => return answer,
        };
        let (claims, id) = match self.refresh_token(db, refresh).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        match blacklist::add(db, &claims, id).await {
            Ok(true) => Answer::value(200, &json!({ "detail": AuthMsg::LoggedOut.now() })),
            Ok(false) => token_blacklisted(),
            Err(error) => internal(error),
        }
    }

    /// `POST {prefix}/logout/all`: every token of the signed-in user.
    pub(super) async fn logout_all(&self, call: RouteCall) -> Answer {
        let (ctx, id) = match self.signed_in(&call).await {
            Ok(found) => found,
            Err(answer) => return answer,
        };
        match blacklist::everywhere(&ctx.db, id, self.config.refresh).await {
            Ok(_) => Answer::value(
                200,
                &json!({ "detail": AuthMsg::LoggedOutEverywhere.now() }),
            ),
            Err(error) => internal(error),
        }
    }
}

/// The application's database as `user` writes it: told who they are
/// (`Application::locals`), before a request knows them.
pub(super) fn as_user<U: AuthUser>(state: &AppState, user: &U) -> Db {
    match state.services.get::<RequestLocals>() {
        Some(locals) => {
            let who = Identity {
                id: user.key().user_key(),
                is_superuser: user.is_superuser(),
                is_staff: user.is_staff(),
                ..Identity::default()
            };
            state.db.with_locals(locals.of(Some(&who)))
        }
        None => state.db.clone(),
    }
}
