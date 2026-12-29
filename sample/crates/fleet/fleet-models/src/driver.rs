//! Driver: the table `fleet_driver`.

use accounts_models::{User, UserId};
use zeste::prelude::*;

/// A driver's grade: a PostgreSQL enumerated type (`driver_grade`), which
/// the domain's migrations create and change. Its values sort in this
/// order, not alphabetically.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, EnumType)]
pub enum DriverGrade {
    #[default]
    #[choice("trainee", "Trainee")]
    Trainee,
    #[choice("driver", "Driver")]
    Driver,
    #[choice("instructor", "Instructor")]
    Instructor,
}

/// Someone who drives trains. A driver may have an account.
#[derive(Debug, Clone, Model)]
#[model(table = "fleet_driver")]
pub struct Driver {
    pub id: DriverId,
    #[column(max_length = 100)]
    pub name: String,
    #[column(max_length = 20, unique)]
    pub licence: String,
    #[fk(User, on_delete = set_null, reverse = drivers)]
    pub user_id: Option<UserId>,
    #[column(db_default = "'trainee'")]
    pub grade: DriverGrade,
}
