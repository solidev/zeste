//! Who holds which level on a line: a table of grants, as
//! `django-guardian`'s for one model. A user or a group of `accounts` holds
//! `Manage`, `Edit` or `Read` on a line; each level brings the ones after
//! it. `Line::granted(user, level)` is the condition,
//! `Line::levels(ctx, &ids)` the levels of a page.

use crate::{Line, LineId};
use zeste::prelude::*;

// ANCHOR: levels
/// What a grant gives on a line: each level brings the ones after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
#[levels(chain)]
pub enum LineLevel {
    /// Edits the line and gives its grants.
    #[choice("MANAGE", "Manages the line")]
    Manage,
    /// Edits the line.
    #[choice("EDIT", "Edits the line")]
    Edit,
    /// Reads what is not public.
    #[choice("READ", "Reads the line")]
    Read,
}
// ANCHOR_END: levels

// ANCHOR: grants
/// A grant of a level on a line, to a user or to a group.
#[derive(Debug, Clone, Model)]
#[model(table = "network_line_grant", grants(target = Line, levels = LineLevel))]
#[check(
    name = "network_line_grant_who_check",
    sql = "user_id IS NOT NULL OR group_id IS NOT NULL"
)]
pub struct LineGrant {
    pub id: LineGrantId,
    #[fk(Line, on_delete = cascade)]
    pub target_id: LineId,
    // Keys of `accounts`, which this crate cannot name: unfollowed, the
    // grants are read by their columns.
    #[fk(table = "accounts_user", on_delete = cascade, unfollowed)]
    pub user_id: Option<zeste::table_key!("accounts_user")>,
    #[fk(table = "accounts_group", on_delete = cascade, unfollowed)]
    pub group_id: Option<zeste::table_key!("accounts_group")>,
    #[column(max_length = 10)]
    pub permission: LineLevel,
}
// ANCHOR_END: grants
