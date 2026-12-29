//! The groups: what the permission rules name.

use zeste::prelude::*;
use zeste_auth::SlugGroups;

/// A group of users.
#[derive(Debug, Clone, Model)]
#[model(table = "lab_group")]
pub struct Group {
    pub id: GroupId,
    #[column(max_length = 50, unique)]
    pub slug: String,
}

// ANCHOR: groups
/// Where zeste-auth reads a user's groups: the link table and its two
/// keys, then the groups' table and the column of their names.
pub fn groups() -> SlugGroups {
    SlugGroups::new(
        "lab_user_groups",
        "user_id",
        "group_id",
        "lab_group",
        "slug",
    )
}
// ANCHOR_END: groups
