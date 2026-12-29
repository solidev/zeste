//! The projects' options, read and changed at one path: a set of
//! `ProjectResource`'s actions.

use zeste::actions;
use zeste::api::{ApiError, Ctx};

use super::{Project, ProjectResource};

#[actions(set = Options)]
impl ProjectResource {
    /// The options, read.
    #[action(GET, path = "options")]
    pub async fn read_options(_ctx: &Ctx, project: Project) -> Result<String, ApiError> {
        Ok(format!("{}'s options", project.name))
    }

    /// The options, changed.
    #[action(PATCH, path = "options")]
    pub async fn set_options(
        _ctx: &Ctx,
        _project: Project,
        #[body] value: String,
    ) -> Result<String, ApiError> {
        Ok(value)
    }
}
