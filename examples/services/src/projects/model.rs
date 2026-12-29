//! The table of the projects.

use zeste::api::Identity;
use zeste::prelude::*;

use crate::accounts::{User, UserId};

/// A user's documents, scanned.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_project")]
pub struct Project {
    pub id: ProjectId,
    #[column(max_length = 200)]
    pub name: String,
    #[fk(User, on_delete = cascade)]
    pub owner_id: UserId,
    /// How many scans the index is to hold, how many it does.
    #[column(default = 0, db_default = "0")]
    pub scans: i32,
    #[column(default = 0, db_default = "0")]
    pub indexed: i32,
}

impl Project {
    /// The projects of a user.
    pub fn owned_by(user: &Identity) -> Query<Project> {
        Query::new().filter(Project::owner_id().eq(user.id))
    }
}
