//! Sending scans.

use zeste::actions;
use zeste::api::{ApiError, Ctx, Uploads};

use super::files::{scans_folder, storage};
use super::{Project, ProjectResource};

// ANCHOR: uploads
#[actions(set = Scans)]
impl ProjectResource {
    /// Sends scans: each stored as it comes, never held whole. Their names.
    #[action(POST, path = "scans", body_limit = "2 GiB", parts(scans = "files"))]
    pub async fn scans(
        ctx: &Ctx,
        project: Project,
        mut uploads: Uploads,
    ) -> Result<Vec<String>, ApiError> {
        let folder = scans_folder(project.id);
        let mut names = Vec::new();
        while let Some(part) = uploads.next().await? {
            let name = part.safe_file_name().ok_or(ApiError::NotFound)?;
            part.save(storage(ctx)?, &format!("{folder}/{name}"))
                .await?;
            names.push(name);
        }
        Ok(names)
    }
}
// ANCHOR_END: uploads
