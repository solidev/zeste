//! The crate's own user and group models, for an application that has
//! none: `auth_user`, `auth_group` and their link, in a domain `auth`.
//! Their keys are typed: `UserId`, `GroupId`, which a model of the
//! application names to point to them (`pub borrower_id: UserId`).
//!
//! ```ignore
//! # // from: examples/api/src/lib.rs#sign-in
//! /// How users sign in: zeste-auth's tokens. An address to mail to is not
//! /// asked, so no code nor reset by mail.
//! fn auth() -> Auth<User> {
//!     Auth::from_env()
//!         // Without ZESTE_JWT_SECRET, a secret everyone knows: to try the
//!         // example, not to deploy it.
//!         .unwrap_or_else(|_| Auth::new("the example's secret, for development only"))
//!         .groups(zeste_auth::models::groups())
//!         .without_codes()
//!         .without_reset()
//! }
//!
//! # // from: examples/api/src/lib.rs#auth
//! .models(zeste_auth::models::migrations())
//! .with(auth())
//! ```

use jiff::Timestamp;
use zeste::migrations::Domain;
use zeste::prelude::*;

use crate::{AuthUser, SlugGroups};

/// A user.
#[derive(Debug, Clone, Model)]
#[model(table = "auth_user")]
#[m2m(name = groups, model = Group, through = "auth_user_groups", from = "user_id", to = "group_id")]
pub struct User {
    /// The user's key.
    pub id: UserId,
    /// The sign-in name, unique.
    #[column(max_length = 150, unique)]
    pub username: String,
    /// The address: empty for none.
    #[column(max_length = 254, db_default = "''")]
    pub email: String,
    /// The first name, Django's (may be empty).
    #[column(max_length = 150, db_default = "''")]
    pub first_name: String,
    /// The last name, Django's (may be empty).
    #[column(max_length = 150, db_default = "''")]
    pub last_name: String,
    /// The password's hash, in Django's format; empty or `!…` for an
    /// unusable one.
    #[column(max_length = 128, db_default = "''")]
    pub password: String,
    /// When the user last signed in.
    pub last_login: Option<Timestamp>,
    /// Whether the user may sign in.
    #[column(db_default = "true")]
    pub is_active: bool,
    /// Whether the user's address is confirmed: written false by a
    /// sign-up.
    #[column(db_default = "true")]
    pub is_confirmed: bool,
    /// Whether the user is staff.
    #[column(db_default = "false")]
    pub is_staff: bool,
    /// Whether the user is a superuser.
    #[column(db_default = "false")]
    pub is_superuser: bool,
    /// When the account was created.
    #[column(db_default = "now()")]
    pub date_joined: Timestamp,
}

/// A group of users, named by its slug in the permission rules.
#[derive(Debug, Clone, Model)]
#[model(table = "auth_group")]
pub struct Group {
    /// The group's key.
    pub id: GroupId,
    /// The slug the rules name (`group("drivers")`), unique.
    #[column(max_length = 150, unique)]
    pub slug: String,
    /// Its name, for people (may be empty).
    #[column(max_length = 150, db_default = "''")]
    pub name: String,
}

impl AuthUser for User {
    const CONFIRMED: Option<&'static str> = Some("is_confirmed");

    fn username(&self) -> &str {
        &self.username
    }
    fn password_hash(&self) -> &str {
        &self.password
    }
    fn email(&self) -> Option<&str> {
        Some(&self.email)
            .filter(|e| !e.is_empty())
            .map(String::as_str)
    }
    fn last_login(&self) -> Option<Timestamp> {
        self.last_login
    }
    fn is_active(&self) -> bool {
        self.is_active
    }
    fn is_superuser(&self) -> bool {
        self.is_superuser
    }
    fn is_staff(&self) -> bool {
        self.is_staff
    }
}

/// The users' groups, through `auth_user_groups`.
pub fn groups() -> SlugGroups {
    SlugGroups::new(
        "auth_user_groups",
        "user_id",
        "group_id",
        "auth_group",
        "slug",
    )
}

/// The tables of the domain `auth`.
pub fn schema() -> Vec<zeste::schema::Table> {
    use zeste::schema::Table;
    vec![Table::of::<User>(), Table::of::<Group>()]
}

/// The domain `auth`: its tables and migrations.
pub fn migrations() -> Domain {
    Domain::embedded(
        "auth",
        concat!(env!("CARGO_MANIFEST_DIR"), "/models-migrations"),
        include!("../models-migrations/embedded.rs"),
        schema(),
    )
}
