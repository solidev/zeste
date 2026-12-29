//! The accounts: users and their groups.

mod group;
mod user;

pub use group::*;
pub use user::*;

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {
    use zeste::schema::Table;
    vec![Table::of::<User>(), Table::of::<Group>()]
}

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {
    zeste::migrations::domain!("accounts", schema())
}
