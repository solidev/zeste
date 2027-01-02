//! What an application says of the plugin: [`Auth::new`] and
//! [`Auth::from_env`], then the builder methods, each setting one field of
//! the plugin's `Config` (`lib.rs`), which the routes, the authenticator
//! and the commands read once it is installed (`plugin.rs`).

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value};
use zeste::api::{ApiError, BoxFuture, Identity};
use zeste::prelude::*;

use super::links::Links;
use super::me::IsUserModel;
use super::register::RegistersUser;
use super::tokens::Jwt;
use super::{Auth, AuthGroups, AuthUser, Config, NoGroups, Parts, me, password, register};

impl<U: AuthUser> Auth<U> {
    /// Tokens signed with `secret`, which is also the reset tokens' key
    /// unless [`Auth::django_secret`] gives Django's.
    pub fn new(secret: &str) -> Auth<U> {
        Auth {
            config: Config {
                jwt: Jwt::new(secret.as_bytes(), None, None),
                jwt_secret: secret.as_bytes().to_vec(),
                secret: secret.to_owned(),
                access: 5 * 60,
                refresh: 15 * 24 * 3600,
                prefix: "/auth".to_owned(),
                hashers: password::Hashers::default(),
                groups: Arc::new(NoGroups),
                identity: None,
                claims: None,
                parts: Parts::default(),
                rotate: false,
                me: None,
                registration: None,
                verify_email: false,
                api_tokens: false,
                links: Links::new(),
                reset_timeout: 3 * 24 * 3600,
                min_password: 8,
                code_length: 6,
                code_ttl: 10 * 60,
                master: None,
                master_for_superusers: false,
                by_ip: Vec::new(),
                by_ip_name: ("loginbyip".to_owned(), "loginbyip".to_owned()),
                in_production: false,
                attempts: zeste::api::Rate::per_minute(5),
                verify_only: false,
                unconfirmed: false,
                reset_unusable: false,
                identity_cache: Default::default(),
                cookies: None,
            },
        }
    }

    /// A browser signed in with cookies: each sign-in's tokens also set
    /// as `HttpOnly` cookies, the access token's read by zeste for every
    /// request without an `Authorization` header (a page, a resource), a
    /// request it authenticates that may change something checked to
    /// come from the site; `token/refresh` and the sign-outs read the
    /// refresh cookie, the sign-outs clear both.
    pub fn cookies(mut self, cookies: crate::Cookies) -> Auth<U> {
        self.config.cookies = Some(cookies);
        self
    }

    /// `ZESTE_JWT_SECRET`, `ZESTE_AUTH_SECRET_KEY` (Django's `SECRET_KEY`,
    /// for the reset tokens; the JWT secret when unset),
    /// `ZESTE_JWT_AUDIENCE`, `ZESTE_JWT_ISSUER`, the master password's
    /// hash, `ZESTE_AUTH_MASTER_PASSWORD_HASH`, the hasher of a new
    /// password, `ZESTE_AUTH_HASHER` and `ZESTE_AUTH_ITERATIONS`
    /// ([`Auth::hasher_from_env`]), and
    /// the front end the mails link to, `ZESTE_AUTH_LINKS`
    /// ([`Links::base`]).
    pub fn from_env() -> Result<Auth<U>, String> {
        // A variable set to nothing is one not set (`zeste::db::settings`):
        // an empty secret is refused as a missing one.
        let var = zeste::db::settings::text;
        let secret =
            var("ZESTE_JWT_SECRET").ok_or_else(|| "ZESTE_JWT_SECRET is not set".to_owned())?;
        let mut auth = Auth::new(&secret);
        if let Some(key) = var("ZESTE_AUTH_SECRET_KEY") {
            auth = auth.django_secret(&key);
        }
        let (aud, iss) = (var("ZESTE_JWT_AUDIENCE"), var("ZESTE_JWT_ISSUER"));
        auth.config.jwt = Jwt::new(secret.as_bytes(), aud, iss);
        if let Some(hash) = var("ZESTE_AUTH_MASTER_PASSWORD_HASH") {
            auth = auth.master_password(&hash);
        }
        auth = auth.hasher_from_env()?;
        auth = auth.identity_ttl_from_env()?;
        if let Some(base) = var("ZESTE_AUTH_LINKS") {
            auth = auth.links(Links::base(&base));
        }
        Ok(auth)
    }

    /// The audience and issuer the tokens carry and must carry (a Django
    /// application's are often its name).
    pub fn audience(mut self, audience: &str, issuer: &str) -> Auth<U> {
        self.config.jwt = Jwt::new(
            &self.config.jwt_secret,
            Some(audience.to_owned()),
            Some(issuer.to_owned()),
        );
        self
    }

    /// Django's `SECRET_KEY`: the reset tokens' key.
    pub fn django_secret(mut self, key: &str) -> Auth<U> {
        self.config.secret = key.to_owned();
        self
    }

    /// How long an access and a refresh token are valid (5 minutes, 15
    /// days by default).
    pub fn lifetimes(mut self, access: Duration, refresh: Duration) -> Auth<U> {
        self.config.access = access.as_secs() as i64;
        self.config.refresh = refresh.as_secs() as i64;
        self
    }

    /// The path every route is below: `/auth` by default (`/auth/token`,
    /// `/auth/me`…); `/api/v3/auth`; `""` for none (`/token`, as a client
    /// written for simplejwt's usual `urls.py` calls it).
    pub fn prefix(mut self, prefix: &str) -> Auth<U> {
        self.config.prefix = match prefix.trim_matches('/') {
            "" => String::new(),
            inner => format!("/{inner}"),
        };
        self
    }

    /// `POST {prefix}/token/refresh` also answers a new refresh token
    /// (`{access, refresh}`), and the one sent is refused from then on:
    /// simplejwt's `ROTATE_REFRESH_TOKENS` and
    /// `BLACKLIST_AFTER_ROTATION`. Off by default: the refresh token is
    /// used until it expires.
    pub fn rotate_refresh(mut self) -> Auth<U> {
        self.config.rotate = true;
        self
    }

    /// `GET {prefix}/me` answers the signed-in user as the application's
    /// serializer `Out` of its user model, and `PATCH {prefix}/me` changes
    /// their own row by its input `In` (its validation, the model's
    /// behaviours and hooks), answering `Out`: dj-rest-auth's
    /// `/auth/user/`. Without it, `GET` answers the basic identity and
    /// there is no `PATCH`.
    ///
    /// ```ignore
    /// # // from: examples/services/src/accounts/mod.rs#me
    /// // `GET` and `PATCH /auth/me`, by the lab's own serializer and input.
    /// let auth = auth.me::<MeOut, MeIn>();
    /// ```
    pub fn me<Out, In>(mut self) -> Auth<U>
    where
        Out: zeste::api::resource::Serializer<Model: IsUserModel<U>> + 'static,
        In: zeste::api::input::Input<
                Model: IsUserModel<U>
                           + zeste::query::Keyed<Key: zeste::query::UserKeyed>
                           + FromRow
                           + zeste::query::ModelWrites
                           + zeste::db::hooks::ModelHooks
                           + Send
                           + Sync,
            > + 'static,
    {
        self.config.me = Some(me::Me::of::<U, Out, In>());
        self
    }

    /// Sign-up: `POST {prefix}/register` creates an account by the
    /// application's input `In` of its user model (its validation, the
    /// model's behaviours and hooks) and a `password` (the minimum
    /// length), to confirm, and mails the token that does
    /// (`auth_register`) at `{prefix}/activate/process`. A name or an
    /// address already taken is said, as a field's error. Turns
    /// [`Auth::with_activation`] on. Off by default.
    ///
    /// ```ignore
    /// # // from: examples/services/src/accounts/mod.rs#registration
    /// // `POST /auth/register`.
    /// let auth = auth.registration::<RegisterIn>();
    /// ```
    pub fn registration<In>(mut self) -> Auth<U>
    where
        In: zeste::api::input::Input<
                Model: RegistersUser<U>
                           + zeste::query::Keyed<Key: zeste::query::UserKeyed>
                           + FromRow
                           + zeste::query::ModelWrites
                           + zeste::db::hooks::ModelHooks
                           + Send
                           + Sync,
            > + 'static,
    {
        self.config.registration = Some(register::Registration::of::<U, In>());
        self.config.parts.activation = true;
        self
    }

    /// Email verification: a user who changes their address through
    /// `PATCH {prefix}/me` keeps the old one until they confirm the new
    /// one, from the mail sent to it (`auth_email_confirm`), at
    /// `POST {prefix}/email/confirm`. The new address waits in
    /// `zeste_auth_email`, valid as long as a reset token. Needs
    /// [`Auth::me`]. Off by default.
    pub fn verify_email(mut self) -> Auth<U> {
        self.config.verify_email = true;
        self
    }

    /// Personal API tokens: a user makes long-lived tokens for their
    /// scripts (`POST {prefix}/tokens`, the token shown once), lists them
    /// (`GET {prefix}/tokens`), revokes one (`DELETE {prefix}/tokens/{id}`).
    /// A token is sent as any (`Authorization: Bearer zeste_…`, or
    /// `Token zeste_…`), its SHA-256 kept in `zeste_auth_api_token`. Off by
    /// default.
    pub fn api_tokens(mut self) -> Auth<U> {
        self.config.api_tokens = true;
        self
    }

    /// The pages of the application's front end that its mails link to:
    /// each mail's context has the `link` (see [`Links`]). None by
    /// default: a mail carries its token or its code.
    pub fn links(mut self, links: Links) -> Auth<U> {
        self.config.links = links;
        self
    }

    /// No sign-in codes (`{prefix}/code`, `{prefix}/code/token`).
    pub fn without_codes(mut self) -> Auth<U> {
        self.config.parts.codes = false;
        self
    }

    /// No password reset by mail (`{prefix}/pwreset`…).
    pub fn without_reset(mut self) -> Auth<U> {
        self.config.parts.reset = false;
        self
    }

    /// No `{prefix}/me`.
    pub fn without_me(mut self) -> Auth<U> {
        self.config.parts.me = false;
        self
    }

    /// No `{prefix}/password`: a user does not change their own password
    /// (a reset, `changepassword` still do).
    pub fn without_password_change(mut self) -> Auth<U> {
        self.config.parts.password = false;
        self
    }

    /// No sign-out (`{prefix}/logout`, `{prefix}/logout/all`).
    pub fn without_logout(mut self) -> Auth<U> {
        self.config.parts.logout = false;
        self
    }

    /// Where the users' groups come from ([`SlugGroups`](crate::SlugGroups), the crate's
    /// [`models::groups`](crate::models::groups)); none by default
    /// ([`NoGroups`]).
    pub fn groups(mut self, groups: impl AuthGroups) -> Auth<U> {
        self.config.groups = Arc::new(groups);
        self
    }

    /// Adds to a request's identity what the application knows of the user
    /// (the structures it belongs to, say): `Identity::with_data`.
    pub fn identity<F>(mut self, f: F) -> Auth<U>
    where
        F: for<'a> Fn(&'a Db, &'a U, Identity) -> BoxFuture<'a, Result<Identity, ApiError>>
            + Send
            + Sync
            + 'static,
    {
        self.config.identity = Some(Arc::new(f));
        self
    }

    /// Claims of the application's in each token.
    pub fn claims(
        mut self,
        f: impl Fn(&U, &mut Map<String, Value>) + Send + Sync + 'static,
    ) -> Auth<U> {
        self.config.claims = Some(Arc::new(f));
        self
    }

    /// A mail that confirms the user's address (`{prefix}/activate`…), to
    /// an active account that has not confirmed it
    /// ([`AuthUser::CONFIRMED`]). Off by default.
    ///
    /// With a user model without that column, it reactivates an inactive
    /// account, as a password reset then does: one the application blocked
    /// too.
    pub fn with_activation(mut self) -> Auth<U> {
        self.config.parts.activation = true;
        self
    }

    /// An account whose address is not confirmed yet
    /// ([`AuthUser::CONFIRMED`]) signs in by its password: accounts
    /// imported from elsewhere, an application that only shows a reminder.
    /// Off by default: it is refused, and told why once its password is
    /// right.
    pub fn unconfirmed_sign_in(mut self) -> Auth<U> {
        self.config.unconfirmed = true;
        self
    }

    /// A reset by mail for an account without a usable password too: one
    /// made from an import, or that signs in by codes. Off by default, as
    /// in Django: the password of such an account may be kept elsewhere (a
    /// directory), and one here would open it still. A reset asked and not
    /// mailed is logged (`zeste::auth`).
    pub fn reset_without_password(mut self) -> Auth<U> {
        self.config.reset_unusable = true;
        self
    }

    /// The shortest new password (8 by default).
    pub fn min_password_length(mut self, length: usize) -> Auth<U> {
        self.config.min_password = length;
        self
    }

    /// Sign-in codes: their digits (6) and how long one is valid (10
    /// minutes).
    pub fn codes(mut self, digits: u32, valid: Duration) -> Auth<U> {
        self.config.code_length = digits.clamp(4, 12);
        self.config.code_ttl = valid.as_secs() as i64;
        self
    }

    /// Attempts allowed per account and per address in a window (5 a
    /// minute by default): sign-ins, codes, resets, activations, sign-ups,
    /// changes of password and of address. Counted in the application's
    /// throttle's counters ([`zeste::api::throttle`]): in the cache's store
    /// when it has one, so shared by every process through Redis. Past
    /// it, a `429` with `Retry-After`, in DRF's words. Counted even when
    /// throttling is off (`ZESTE_THROTTLE=off`, a test).
    pub fn attempts(mut self, attempts: u32, window: Duration) -> Auth<U> {
        self.config.attempts = zeste::api::Rate::new(
            attempts,
            window.as_secs().clamp(1, u64::from(u32::MAX)) as u32,
        );
        self
    }

    /// A password that opens any account (not a superuser's, unless
    /// [`Auth::master_password_for_superusers`]): given as its hash, in a
    /// format the plugin reads (pbkdf2, argon2), never in clear. Off by default.
    pub fn master_password(mut self, hash: &str) -> Auth<U> {
        self.config.master = Some(hash.to_owned());
        self
    }

    /// The master password ([`Auth::master_password`]) opens a superuser's
    /// account too. Off by default.
    pub fn master_password_for_superusers(mut self) -> Auth<U> {
        self.config.master_for_superusers = true;
        self
    }

    /// Sign-in by address: a request from `network` (`10.2.0.0/16`) that
    /// signs in with the special name and password ([`Auth::ip_credentials`],
    /// `loginbyip`) is the user `username`. Off by default.
    pub fn sign_in_by_ip(mut self, network: &str, username: &str) -> Result<Auth<U>, String> {
        let (address, bits) = match network.split_once('/') {
            Some((a, b)) => (
                a,
                b.parse::<u8>()
                    .map_err(|_| format!("{network}: not a network"))?,
            ),
            None => (network, if network.contains(':') { 128 } else { 32 }),
        };
        let address: IpAddr = address
            .parse()
            .map_err(|_| format!("{network}: not a network"))?;
        self.config.by_ip.push((address, bits, username.to_owned()));
        Ok(self)
    }

    /// The name and password that ask for a sign-in by address.
    pub fn ip_credentials(mut self, name: &str, password: &str) -> Auth<U> {
        self.config.by_ip_name = (name.to_owned(), password.to_owned());
        self
    }

    /// The master password or sign-in by address is meant for production:
    /// without this, either one is warned about when the application
    /// starts.
    pub fn allow_in_production(mut self) -> Auth<U> {
        self.config.in_production = true;
        self
    }

    /// Only checks the tokens: another service issues them (Django, while
    /// an application moves to zeste module by module), with the same
    /// secret, audience and issuer. No route is mounted (`/auth/token`,
    /// the codes, the resets), no table is added (`zeste_auth_code`,
    /// `zeste_auth_blacklist`, `zeste_auth_email`), no command; the users, their groups and
    /// [`Auth::identity`] are read as usual.
    pub fn verify_only(mut self) -> Auth<U> {
        self.config.verify_only = true;
        self
    }
}
