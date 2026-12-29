//! A project's files in the storage: their keys, and those downloaded.

use std::time::Duration;

use zeste::actions;
use zeste::api::{ApiError, Cache, Ctx, Download};
use zeste::storage::Storage;

use super::{Project, ProjectId, ProjectResource};

/// The folder of a project's scans.
pub fn scans_folder(project: ProjectId) -> String {
    format!("projects/{project}/scans")
}

/// The key of a project's index.
pub fn index_key(project: ProjectId) -> String {
    format!("projects/{project}/exports/index.txt")
}

/// The key of an export, by its name: a 404 for a name that is none.
fn export_key(project: &Project, name: &str) -> Result<String, ApiError> {
    match name {
        "index.txt" => Ok(index_key(project.id)),
        _ => Err(ApiError::NotFound),
    }
}

// ANCHOR: download
#[actions(set = Exports)]
impl ProjectResource {
    /// A file made from the project: `GET /projects/{id}/exports/index.txt`.
    #[action(GET, path = "exports/{name}", file = "text/plain")]
    pub async fn export(project: Project, #[path] name: String) -> Result<Download, ApiError> {
        let key = export_key(&project, &name)?;
        // ANCHOR: cache
        // Kept an hour by the user's browser, by no proxy.
        let kept = Cache::private(Duration::from_secs(3600));
        let file = Download::stored(key).cache(kept);
        // ANCHOR_END: cache
        Ok(file.named(&name).attachment())
    }
}
// ANCHOR_END: download

/// The application's storage.
pub fn storage(ctx: &Ctx) -> Result<&Storage, ApiError> {
    ctx.service::<Storage>()
        .ok_or_else(|| internal("no storage"))
}

/// A mistake of the application's own.
pub fn internal(what: &str) -> ApiError {
    ApiError::Internal(what.to_owned())
}
