//! Who holds which level on a region, down the regions' tree: a grant on a
//! country reaches its regions and their areas; a region marked
//! `restricted` takes nothing from above, except a manager's.
//! `Region::granted(user, level)` walks the tree, `Region::navigable(user)`
//! gives the regions above the ones held, `Region::levels(ctx, &ids)` the
//! levels of a page.

use crate::{Region, RegionId};
use zeste::prelude::*;

/// What a grant gives on a region: each level brings the ones after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
#[levels(chain)]
pub enum RegionLevel {
    /// Manages the region and its grants, restricted or not.
    #[choice("MANAGE", "Manages the region")]
    Manage,
    /// Edits the region's stations.
    #[choice("EDIT", "Edits the region")]
    Edit,
    /// Reads the region.
    #[choice("READ", "Reads the region")]
    Read,
}

// ANCHOR: grants
/// A grant of a level on a region and everything below it.
#[derive(Debug, Clone, Model)]
#[model(
    table = "network_region_grant",
    grants(target = Region, levels = RegionLevel,
           down(cut = restricted, keeps = [Manage]))
)]
#[check(
    name = "network_region_grant_who_check",
    sql = "user_id IS NOT NULL OR group_id IS NOT NULL"
)]
pub struct RegionGrant {
    pub id: RegionGrantId,
    #[fk(Region, on_delete = cascade)]
    pub target_id: RegionId,
    #[fk(table = "accounts_user", on_delete = cascade, unfollowed)]
    pub user_id: Option<zeste::table_key!("accounts_user")>,
    #[fk(table = "accounts_group", on_delete = cascade, unfollowed)]
    pub group_id: Option<zeste::table_key!("accounts_group")>,
    #[column(max_length = 10)]
    pub permission: RegionLevel,
}
// ANCHOR_END: grants
