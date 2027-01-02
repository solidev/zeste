//! The users.

use zeste::prelude::*;
use zeste_auth::AuthUser;

use super::Group;

/// A user of the lab. Its `password`, `last_login` and `is_active` are
/// `zeste_auth::user_base`'s; its `is_confirmed`, `user_confirmed`'s.
#[zeste::with_fields(zeste_auth::user_base, zeste_auth::user_confirmed)]
#[derive(Debug, Clone, Model)]
#[model(table = "lab_user")]
#[m2m(name = groups, model = Group, through = "lab_user_groups", from = "user_id", to = "group_id")]
pub struct User {
    pub id: UserId,
    #[column(max_length = 150, unique)]
    pub username: String,
    #[column(max_length = 254, unique)]
    pub email: Option<String>,
    #[column(max_length = 100, db_default = "''")]
    pub full_name: String,
    #[column(db_default = "false")]
    pub is_superuser: bool,
    #[column(db_default = "false")]
    pub is_staff: bool,
}

/// What zeste-auth reads of a user.
impl AuthUser for User {
    const CONFIRMED: Option<&'static str> = Some("is_confirmed");

    fn username(&self) -> &str {
        &self.username
    }
    fn password_hash(&self) -> &str {
        &self.password
    }
    fn email(&self) -> Option<&str> {
        self.email.as_deref()
    }
    fn last_login(&self) -> Option<jiff::Timestamp> {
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
