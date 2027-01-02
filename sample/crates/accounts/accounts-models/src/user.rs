//! User: the table `accounts_user`.

use crate::Group;
use network_models::{Station, StationId};
use zeste::prelude::*;

/// A user. Its `password`, `last_login` and `is_active` are
/// `zeste_auth::user_base`'s: the columns signing in needs; its
/// `is_confirmed`, `user_confirmed`'s: a sign-up's address to confirm.
///
/// A station's manager is a user, and the stations are a domain below
/// this one: their key names this table, and the relation along it is
/// declared where both models are seen, in `network-shared`
/// (`Station::manager()`, `User::managed_stations()`).
#[zeste::with_fields(zeste_auth::user_base, zeste_auth::user_confirmed)]
#[derive(Debug, Clone, Model)]
#[model(table = "accounts_user")]
#[m2m(name = groups, model = Group, through = "accounts_user_groups", from = "user_id", to = "group_id")]
pub struct User {
    pub id: UserId,
    #[column(max_length = 150, unique)]
    pub username: String,
    #[column(db_default = "false")]
    pub is_superuser: bool,
    /// The railway's own people: they see and change everything.
    #[column(db_default = "false")]
    pub is_staff: bool,
    /// The token of the sample's sign-in scheme: `Authorization: Bearer …`.
    #[column(max_length = 64, unique)]
    pub token: Option<String>,
    /// Where the railway writes to them: a reservation's confirmation.
    #[column(max_length = 254)]
    pub email: Option<String>,
    #[fk(Station, on_delete = set_null, name = home_station, reverse = residents)]
    pub home_station_id: Option<StationId>,
}

/// What `zeste-auth` reads of a user.
impl zeste_auth::AuthUser for User {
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
