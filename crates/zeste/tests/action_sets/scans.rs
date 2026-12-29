//! The projects' scans: a set of `ProjectResource`'s actions.

use zeste::actions;
use zeste::api::{ApiError, Ctx};

use super::{Project, ProjectResource};

#[actions(set = Scans)]
impl ProjectResource {
    /// A scan uploaded (here, its name).
    #[action(POST, path = "scans")]
    pub async fn upload(
        _ctx: &Ctx,
        project: Project,
        #[body] page: String,
    ) -> Result<String, ApiError> {
        Ok(format!("{}: {page}", project.name))
    }
}
