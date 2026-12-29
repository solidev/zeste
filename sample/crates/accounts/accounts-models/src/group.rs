//! Group: the table `accounts_group`.

use zeste::prelude::*;

/// The users' groups, by their slugs: what the permission rules name.
pub fn auth_groups() -> zeste_auth::SlugGroups {
    zeste_auth::SlugGroups::new(
        "accounts_user_groups",
        "user_id",
        "group_id",
        "accounts_group",
        "slug",
    )
}

/// A group of users.
#[derive(Debug, Clone, Model)]
#[model(table = "accounts_group")]
pub struct Group {
    pub id: GroupId,
    #[column(max_length = 50, unique)]
    pub slug: String,
}
