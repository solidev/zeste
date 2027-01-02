//! Signing in for zeste applications: tokens, passwords, reset,
//! activation, sign-in codes, on the application's own user and group
//! models.
//!
//! ```ignore
//! # // from: examples/services/src/accounts/mod.rs#auth
//! /// Signing in on the lab's own users. The codes, the resets and the
//! /// activations go through the application's mailer.
//! pub fn auth() -> Auth<User> {
//!     let auth = Auth::<User>::from_env() // ZESTE_JWT_SECRET
//!         // Without it, a secret everyone knows: to try the example, not to
//!         // deploy it.
//!         .unwrap_or_else(|_| Auth::new("the example's secret, for development only"))
//!         .groups(groups());
//!     // `GET` and `PATCH /auth/me`, by the lab's own serializer and input.
//!     let auth = auth.me::<MeOut, MeIn>();
//!     // `POST /auth/register`.
//!     let auth = auth.registration::<RegisterIn>();
//!     auth.links(
//!         Links::base("https://app.example.com")
//!             // One of its own for a kind of mail.
//!             .reset("https://app.example.com/#/password?user={username}&token={token}"),
//!     )
//! }
//!
//! # // from: examples/services/src/accounts/group.rs#groups
//! /// Where zeste-auth reads a user's groups: the link table and its two
//! /// keys, then the groups' table and the column of their names.
//! pub fn groups() -> SlugGroups {
//!     SlugGroups::new(
//!         "lab_user_groups",
//!         "user_id",
//!         "group_id",
//!         "lab_group",
//!         "slug",
//!     )
//! }
//!
//! # // from: examples/services/src/lib.rs#mail
//! .with(
//!     zeste::mail::Mailer::from_env()?
//!         .from("The lab <noreply@lab.example>")
//!         .templates_dir(MAILS)?,
//! )
//!
//! # // from: examples/services/src/lib.rs#auth
//! .with(accounts::auth())
//! ```
//!
//! Every route is below one prefix, `/auth` unless [`Auth::prefix`] says
//! another (`""`: `/token`, as simplejwt's `urls.py` often has it):
//!
//! | Route | Body | Answer |
//! | --- | --- | --- |
//! | `POST /auth/token` | `username` (or an email), `password` | `{refresh, access}` |
//! | `POST /auth/token/refresh` | `refresh` | `{access}`; `{access, refresh}` with [`Auth::rotate_refresh`] |
//! | `GET /auth/me` | | the signed-in user: `{id, username, email, is_staff, is_superuser, groups}`, or the application's serializer ([`Auth::me`]) |
//! | `PATCH /auth/me` | the application's input ([`Auth::me`]) | the same |
//! | `POST /auth/password` | `old_password`, `new_password` | `{detail, refresh, access}`; the user's other tokens refused |
//! | `POST /auth/logout` | `refresh` | `{detail}`; the refresh token refused |
//! | `POST /auth/logout/all` | | `{detail}`; every token of the signed-in user refused |
//! | `POST /auth/code` | `username` | `{success: true}`; a mail with a sign-in code |
//! | `POST /auth/code/token` | `username`, `code` | `{refresh, access}` |
//! | `POST /auth/pwreset` | `username` | `{success: true}`; a mail with a reset token |
//! | `POST /auth/pwreset/process` | `username`, `token`, `password` | `{success}` |
//! | `POST /auth/activate` | `username` | `{success: true}`, with [`Auth::with_activation`] |
//! | `POST /auth/activate/process` | `username`, `token` | `{success}` |
//! | `POST /auth/register` | the application's input, `password` | 201 `{detail}`, with [`Auth::registration`]; a mail with the activation token |
//! | `POST /auth/email/confirm` | `token` | `{detail, email}`, with [`Auth::verify_email`] |
//!
//! Each part can be left out (`.without_codes()`, `.without_reset()`,
//! `.without_me()`, `.without_password_change()`, `.without_logout()`);
//! activation, sign-up and email verification are off unless turned on.
//! The mails are the mailer's templates `auth_code`, `auth_pwreset`,
//! `auth_activate`, `auth_register`, `auth_email_confirm`, with the
//! plugin's defaults, and link to the application's pages ([`Links`]).
//! The plugin also adds the commands `createsuperuser`, `changepassword`
//! and `auth-clean`.
//!
//! The tokens are simplejwt's (HS256, `user_id`, `token_type`, `jti`), the
//! passwords and the reset tokens Django's: a database Django signs in to
//! is signed in to by zeste the same, during a transition. The plugin is
//! the application's authenticator: a bearer token that is a JWT is
//! checked here, another goes to the authenticator the application had.

#![warn(missing_docs)]
// No new panic in the code a request or a job runs (the book, "Working on
// zeste"): each one left says why it cannot happen, where it is allowed.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

use std::net::IpAddr;
use std::sync::Arc;

use jiff::Timestamp;
use serde_json::{Map, Value};
use zeste::api::{ApiError, Authenticate, BoxFuture, Identity};
use zeste::migrations::Domain;
use zeste::prelude::*;
use zeste::query::{Keyed, UserKeyed};

pub mod api_tokens;
pub mod blacklist;
pub mod email;
pub mod links;
pub mod me;
#[doc(hidden)]
pub mod me_checks;
pub mod models;
#[cfg(feature = "pages")]
pub mod pages;
pub mod password;
#[doc(hidden)]
pub mod registration_checks;
pub mod tokens;

// The crate's inside. This file holds the types the others share: the
// plugin `Auth` and its `Config`, the services' structs (`Routes`,
// `Authenticator`, `Creator`, `Passwords`), the table of the sign-in codes;
// their behaviour is in the files below.
//
// - `options.rs`: `Auth::new`, `from_env` and the builder methods;
// - `plugin.rs`: the install, which reads the `Config` they wrote;
// - `routes.rs`: the routes' handlers, `openapi.rs` their description;
// - `authenticator.rs`: a request's bearer token checked;
// - `users.rs`: the user model read and written, `groups.rs` their groups;
// - `creator.rs`: the users of the tests and of `createsuperuser`;
// - `commands.rs`: `createsuperuser`, `changepassword`;
// - `register.rs`, `me.rs`: the application's input and serializer, typed
//   away, for sign-up and `/me`;
// - `network.rs`: the addresses a sign-in by address reads.
mod authenticator;
mod browser;
mod commands;
mod cookies;
mod creator;
mod groups;
mod hashing;
mod identity_cache;
mod lang;
mod messages;
mod migrations_uuid;
mod network;
mod openapi;
mod options;
mod plugin;
mod register;
mod renewal;
mod routes;
mod users;

pub use cookies::Cookies;
pub use groups::{AuthGroups, Memberships, NoGroups, SlugGroups};
pub use identity_cache::IdentityCache;
pub use links::Links;
pub use me::IsUserModel;
pub use register::RegistersUser;
pub use users::passwords;

use tokens::Jwt;

/// What the crate needs of the application's user model.
///
/// Its key is an integer, raw (`i64`) or typed by its table (`UserId`):
/// the plugin reads it through [`Keyed`], and carries it raw in the tokens
/// and in the request's [`Identity`].
pub trait AuthUser: Model + Keyed<Key: UserKeyed> + FromRow + Send + Sync + 'static {
    /// The columns a sign-in name is looked up in, without case: the
    /// first for a name, the others too for a name with an `@`.
    const LOGIN: &'static [&'static str] = &["username", "email"];
    /// The password's column: its hash, in Django's format.
    const PASSWORD: &'static str = "password";
    /// The column a sign-in writes its time to; `None` for a model without
    /// one. A reset token is made of it: signing in again voids one.
    const LAST_LOGIN: Option<&'static str> = Some("last_login");
    /// The column that says an account is active: a sign-up writes it false,
    /// an activation true, unless the model has [`AuthUser::CONFIRMED`];
    /// `None` for a model whose accounts are all active.
    const IS_ACTIVE: Option<&'static str> = Some("is_active");
    /// The address's column: where a sign-up writes it, where a confirmed
    /// address goes ([`Auth::verify_email`]).
    const EMAIL: Option<&'static str> = Some("email");

    /// The column that says the user's address is confirmed, a `bool`
    /// apart from [`AuthUser::IS_ACTIVE`]; `None`, the default, for a
    /// model without one. With it, a sign-up writes it false; the mailed
    /// link, a reset and a mailed code write it true; and `is_active` is
    /// the application's alone: an account it blocked stays blocked.
    /// Without it, `is_active` says both, and a blocked account can
    /// activate itself again. The column is read by its name: no method.
    const CONFIRMED: Option<&'static str> = None;

    /// The user's sign-in name: in the mails, the `/me` answer, the
    /// commands.
    fn username(&self) -> &str;
    /// The password's hash, as stored ([`AuthUser::PASSWORD`]).
    fn password_hash(&self) -> &str;
    /// The user's address, if they have one: where the mails go.
    fn email(&self) -> Option<&str>;
    /// When the user last signed in ([`AuthUser::LAST_LOGIN`]); none by
    /// default.
    fn last_login(&self) -> Option<Timestamp> {
        None
    }
    /// Whether the user may sign in; `true` by default. An inactive user's
    /// tokens are refused too.
    fn is_active(&self) -> bool {
        true
    }
    /// Whether the user is a superuser: their identity and their tokens
    /// say so (`su`). `false` by default.
    fn is_superuser(&self) -> bool {
        false
    }
    /// Whether the user is staff: their identity says so. `false` by
    /// default.
    fn is_staff(&self) -> bool {
        false
    }
}

// `password`, `last_login` and `is_active`: Django's `AbstractBaseUser`.
// (`#[zeste::with_fields(zeste_auth::user_base)]`)
zeste::field_group!(
    pub user_base {
        #[column(max_length = 128, db_default = "''")]
        pub password: ::std::string::String,
        pub last_login: ::core::option::Option<::zeste::db::jiff::Timestamp>,
        #[column(db_default = "true")]
        pub is_active: bool,
    }
);

// The column of a confirmed address, for a user model that has one: beside
// `user_base`, with `const CONFIRMED: Option<&'static str> =
// Some("is_confirmed")` in its `AuthUser`.
zeste::field_group!(
    pub user_confirmed {
        #[column(db_default = "true")]
        pub is_confirmed: bool,
    }
);

/// [`Auth::identity`]: what the application adds to a request's identity.
type IdentityHook<U> = Arc<
    dyn for<'a> Fn(&'a Db, &'a U, Identity) -> BoxFuture<'a, Result<Identity, ApiError>>
        + Send
        + Sync,
>;
/// [`Auth::claims`]: the application's claims in each token.
type ClaimsHook<U> = Arc<dyn Fn(&U, &mut Map<String, Value>) + Send + Sync>;

/// The sign-in plugin: see the [crate].
pub struct Auth<U: AuthUser> {
    config: Config<U>,
}

/// What [`Auth`]'s builder sets and the installed plugin reads (shared,
/// in an `Arc`, by the routes, the authenticator and the commands).
struct Config<U: AuthUser> {
    /// Signs and checks the tokens: the secret, the audience, the issuer.
    jwt: Jwt,
    /// The JWT secret, kept for [`Auth::audience`] to sign with again.
    jwt_secret: Vec<u8>,
    /// Django's `SECRET_KEY`, for the reset tokens.
    secret: String,
    /// How long an access token is valid, in seconds.
    access: i64,
    /// How long a refresh token is valid, in seconds; a mark of the
    /// blacklist is kept as long.
    refresh: i64,
    /// The path every route is below: `/auth`, or none.
    prefix: String,
    /// The formats of stored passwords read; the first hashes new ones.
    hashers: password::Hashers,
    /// Where a user's groups come from.
    groups: Arc<dyn AuthGroups>,
    /// The application's additions to a request's identity.
    identity: Option<IdentityHook<U>>,
    /// The application's claims in each token.
    claims: Option<ClaimsHook<U>>,
    /// The groups of routes mounted.
    parts: Parts,
    /// A refresh gives a new refresh token, the old one refused.
    rotate: bool,
    /// The application's serializer and input of `GET`/`PATCH /me`.
    me: Option<me::Me>,
    /// The application's input of `POST /register`.
    registration: Option<register::Registration>,
    /// A new address waits for its confirmation.
    verify_email: bool,
    /// Personal API tokens: their routes, and the authenticator reads
    /// them ([`Auth::api_tokens`]).
    api_tokens: bool,
    /// The front end's pages the mails link to.
    links: Links,
    /// How long a reset, activation or email token is valid, in seconds
    /// (Django's `PASSWORD_RESET_TIMEOUT`, 3 days).
    reset_timeout: i64,
    /// An account whose address is not confirmed signs in by its password
    /// ([`Auth::unconfirmed_sign_in`]).
    unconfirmed: bool,
    /// A reset is mailed to an account without a usable password
    /// ([`Auth::reset_without_password`]).
    reset_unusable: bool,
    /// The shortest new password.
    min_password: usize,
    /// The digits of a sign-in code.
    code_length: u32,
    /// How long a sign-in code is valid, in seconds.
    code_ttl: i64,
    /// The master password's hash.
    master: Option<String>,
    /// The master password opens a superuser's account too.
    master_for_superusers: bool,
    /// Sign-in by address: a network (its address and its bits) and the
    /// user it signs in.
    by_ip: Vec<(IpAddr, u8, String)>,
    /// The name and password that ask for a sign-in by address.
    by_ip_name: (String, String),
    /// The master password and sign-in by address are meant: not warned
    /// about.
    in_production: bool,
    /// The attempts allowed per account and per address.
    attempts: zeste::api::Rate,
    /// Only check tokens another service issues: no route, no table.
    verify_only: bool,
    /// How the identities are kept (`cache_identity`).
    identity_cache: identity_cache::Settings,
    /// A browser signed in with cookies ([`Auth::cookies`]).
    cookies: Option<cookies::Cookies>,
}

/// The groups of routes mounted.
struct Parts {
    /// `{prefix}/code`, `code/token`.
    codes: bool,
    /// `{prefix}/pwreset`, `pwreset/process`.
    reset: bool,
    /// `{prefix}/activate`, `activate/process`.
    activation: bool,
    /// `{prefix}/me`.
    me: bool,
    /// `{prefix}/password`.
    password: bool,
    /// `{prefix}/logout`, `logout/all`.
    logout: bool,
}

impl Default for Parts {
    fn default() -> Parts {
        Parts {
            codes: true,
            reset: true,
            activation: false,
            me: true,
            password: true,
            logout: true,
        }
    }
}

/// The passwords of the users `U`, by the plugin's rules: its minimum
/// length, its hasher (`Auth::min_password_length`,
/// `Auth::hasher`); and their sign-ins, ended everywhere
/// ([`Passwords::sign_out`]). The plugin's service for a user's
/// credentials, from code (an admin's command); [`passwords`] gives it
/// from the application.
pub struct Passwords<U> {
    /// The formats read, the first of which hashes new passwords.
    hashers: password::Hashers,
    /// The shortest password.
    min_length: usize,
    /// How long a refresh token lives, in seconds: how long a sign-out's
    /// mark is kept.
    refresh: i64,
    _user: std::marker::PhantomData<fn() -> U>,
}

impl<U> Clone for Passwords<U> {
    fn clone(&self) -> Self {
        Passwords {
            hashers: self.hashers.clone(),
            min_length: self.min_length,
            refresh: self.refresh,
            _user: std::marker::PhantomData,
        }
    }
}

/// A sign-in code sent, hashed: `zeste_auth_code`.
#[derive(Debug, Clone, Model)]
#[model(table = "zeste_auth_code")]
pub struct CodeRow {
    /// The row's key.
    pub id: i64,
    /// The user the code was sent to: one code per user, a new one replaces
    /// it.
    #[column(index, sql = "bigint")]
    // A `uuid` for a user model keyed by one (`migrations_uuid`).
    pub user_id: zeste::query::UserKey,
    /// The code's hash (SHA-256 of the secret, the user and the code): the
    /// code itself is only in the mail.
    #[column(max_length = 64)]
    pub hash: String,
    /// When it stops working.
    pub expires: Timestamp,
    /// The attempts made with it: five at most.
    #[column(db_default = "0")]
    pub attempts: i32,
    /// When it was sent.
    pub created: Timestamp,
}

/// The domain `zeste_auth`: the tables `zeste_auth_code`,
/// `zeste_auth_blacklist` and `zeste_auth_email`, for a user model keyed by
/// an integer (their `user_id` a `bigint`).
pub fn migrations() -> Domain {
    Domain::embedded(
        "zeste_auth",
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations"),
        include!("../migrations/embedded.rs"),
        tables("bigint"),
    )
}

/// The same domain for a user model keyed by a UUID: the same tables,
/// their `user_id` a `uuid`, from migrations of their own
/// (`migrations-uuid`).
pub fn migrations_uuid() -> Domain {
    Domain::embedded(
        "zeste_auth",
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations-uuid"),
        include!("../migrations-uuid/embedded.rs"),
        tables("uuid"),
    )
}

/// The domain for the user model `U`: by the SQL type of its key.
pub fn migrations_for<U: AuthUser>() -> Domain {
    match <zeste::query::RawKeyOf<U> as zeste::query::Key>::SQL_TYPE {
        "uuid" => migrations_uuid(),
        _ => migrations(),
    }
}

/// The domain's tables, their `user_id` of the SQL type `user_key`.
fn tables(user_key: &'static str) -> Vec<zeste::schema::Table> {
    [
        zeste::schema::Table::of::<CodeRow>(),
        zeste::schema::Table::of::<blacklist::BlacklistRow>(),
        zeste::schema::Table::of::<email::PendingEmail>(),
        zeste::schema::Table::of::<api_tokens::ApiTokenRow>(),
    ]
    .into_iter()
    .map(|table| with_user_key(table, user_key))
    .collect()
}

/// `table` with its column `user_id` of the SQL type `user_key`: the
/// rows' structs say `bigint`, a UUID-keyed application's tables `uuid`.
fn with_user_key(table: zeste::schema::Table, user_key: &'static str) -> zeste::schema::Table {
    if user_key == "bigint" {
        return table;
    }
    let columns: Vec<zeste::schema::ColumnDef> = table
        .columns
        .iter()
        .map(|column| match column.name {
            "user_id" => zeste::schema::ColumnDef {
                sql_type: user_key,
                ..*column
            },
            _ => *column,
        })
        .collect();
    zeste::schema::Table {
        columns: Box::leak(columns.into_boxed_slice()),
        ..table
    }
}

/// The plugin's routes: each handler is a method (`routes.rs` and its
/// children), sharing the configuration.
struct Routes<U: AuthUser> {
    config: Arc<Config<U>>,
}

/// The plugin as the application's authenticator (`authenticator.rs`):
/// it checks a JWT bearer token, and hands any other credentials to the
/// authenticator the application had, `fallback`.
struct Authenticator<U: AuthUser> {
    config: Arc<Config<U>>,
    fallback: Arc<dyn Authenticate>,
    /// The identities kept, when the application keeps them.
    cache: Option<Arc<IdentityCache>>,
}

/// The users of the tests (`zeste::testing`'s `t.user(..)`) and of
/// `createsuperuser`, in the model `U`.
struct Creator<U: AuthUser> {
    config: Arc<Config<U>>,
    /// Their passwords' hasher: PBKDF2 with a few iterations for a test's,
    /// the plugin's for
    /// `createsuperuser`.
    hashers: password::Hashers,
    /// Their address is said confirmed: who is made on the terminal
    /// (`createsuperuser`) has no mail to answer before signing in.
    confirmed: bool,
}
