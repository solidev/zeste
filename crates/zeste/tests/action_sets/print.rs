//! The projects' printing, the staff's: a set of `ProjectResource`'s
//! actions, one on an object and one on the list.

use zeste::actions;
use zeste::api::{ApiError, Ctx};

use super::{Project, ProjectResource};

#[actions(set = Print)]
impl ProjectResource {
    /// A project printed.
    #[action(POST, path = "print")]
    pub async fn print(_ctx: &Ctx, project: Project) -> Result<i64, ApiError> {
        Ok(project.id)
    }

    /// The printers.
    #[action(GET, path = "printers")]
    pub async fn printers(_ctx: &Ctx) -> Result<Vec<String>, ApiError> {
        Ok(vec!["hall".to_owned()])
    }
}
