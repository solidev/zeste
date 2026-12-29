//! Passenger: the table `booking_passenger`.

use accounts_models::{User, UserId};
use zeste::db::types::Uuid;
use zeste::prelude::*;

/// Someone who travels. A passenger may have an account. Keyed by a
/// UUID (made by zeste, version 7), as a reservation: the railway's other
/// models are keyed by integers.
#[derive(Debug, Clone, Model)]
#[model(table = "booking_passenger", key = Uuid)]
pub struct Passenger {
    pub id: PassengerId,
    #[column(max_length = 100)]
    pub name: String,
    #[column(max_length = 200)]
    pub email: Option<String>,
    #[fk(User, on_delete = set_null, reverse = passengers)]
    pub user_id: Option<UserId>,
}
