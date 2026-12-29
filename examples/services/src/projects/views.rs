//! The projects resource; its actions are in four sets, a file each.

use zeste::Resource;
use zeste::api::resource::Writes;
use zeste::api::{ApiError, Ctx};
use zeste::prelude::*;

use super::{Project, files, indexing, progress, scans};

/// A project as it goes out.
#[zeste::serializer(model = Project, fields = all, mandatory(id))]
pub struct ProjectOut;

/// What is written of a project: its name.
#[zeste::input(model = Project, fields(name))]
pub struct ProjectIn;

/// A signed-in user's own projects.
#[derive(Resource)]
#[resource(
    model = Project,
    path = "projects",
    out = ProjectOut,
    input = ProjectIn,
    mode = Mine,
    hooks,
    hooks_write(owner),
    actions(scans::Scans, indexing::Indexing, files::Exports, progress::Live)
)]
#[rule(authenticated, mode = Mine)]
#[mode(Mine, query = Project::owned_by(user))]
#[ordering(by(id, name), default("name"))]
pub struct ProjectResource;

/// The one mode: one's own projects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mine;

impl Writes for ProjectResource {
    /// The project is its creator's.
    async fn creating(
        ctx: &Ctx,
        _input: &ProjectIn,
        insert: Insert<Project>,
    ) -> Result<Insert<Project>, ApiError> {
        let user = ctx.user.as_ref().ok_or(ApiError::Unauthorized)?;
        Ok(insert.value(Project::owner_id(), user.id))
    }
}
