//! Asking for the index of a project's scans: a job is queued.

use zeste::actions;
use zeste::api::{ApiError, Ctx};
use zeste::jobs::Jobs;

use super::files::{internal, scans_folder, storage};
use super::{IndexScans, Project, ProjectColumn, ProjectResource};

#[actions(set = Indexing)]
impl ProjectResource {
    /// Asks for the index of the scans: a job makes it. The job's run.
    #[action(POST, status = 202)]
    pub async fn index(ctx: &Ctx, mut project: Project) -> Result<i64, ApiError> {
        let folder = scans_folder(project.id);
        let scans = storage(ctx)?.keys(Some(&folder)).await?.len();
        project.scans = i32::try_from(scans).unwrap_or(i32::MAX);
        project.indexed = 0;
        project
            .update(&ctx.db, &[ProjectColumn::Scans, ProjectColumn::Indexed])
            .await?;
        // ANCHOR: queue
        let jobs = ctx.service::<Jobs>().ok_or_else(|| internal("no jobs"))?;
        let job = IndexScans {
            project: project.id,
        };
        // In the request's transaction: queued only if it commits.
        let run = jobs.queue(&ctx.db, job).await;
        // ANCHOR_END: queue
        run.map_err(|error| internal(&error.to_string()))
    }
}
