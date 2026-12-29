//! The lines a user may read by their grants: a resource whose mode is a
//! query on `Line::granted`, the condition `#[model(grants(..))]` gives
//! (`network_models::LineGrant`). The list, its count, its filters, each
//! line and the re-read after a write follow it: a line outside it is a
//! 404. Django's `get_queryset()` on a manager's `readable(user)`.

use network_models::{Line, LineLevel};
use zeste::Resource;
use zeste::prelude::*;

use crate::lines::LineOut;

// ANCHOR: mode
/// Who sees which lines here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantedMode {
    /// The staff: every line.
    All,
    /// A signed-in user: the lines they, or one of their groups, hold
    /// `Read` on (`Edit` and `Manage` bring it).
    Granted,
}

/// The lines by their grants: read-only, the levels sent on request
/// (`?fields=id,code,user_level`).
#[derive(Resource)]
#[resource(model = Line, path = "granted_lines", out = LineOut, mode = GrantedMode)]
#[rule(staff, mode = GrantedMode::All)]
#[rule(authenticated, mode = GrantedMode::Granted)]
#[mode(GrantedMode::All, query = Query::new())]
#[mode(GrantedMode::Granted, query = Query::new().filter(Line::granted(user, LineLevel::Read)))]
#[ordering(by(id, code), default("id"))]
pub struct GrantedLineResource;
// ANCHOR_END: mode
