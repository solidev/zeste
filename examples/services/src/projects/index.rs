//! The job that indexes a project's scans.

use serde::{Deserialize, Serialize};
use zeste::events::Publish;
use zeste::jobs::{Job, JobCtx, JobError};
use zeste::mail::Mailer;
use zeste::prelude::*;
use zeste::storage::Storage;

use super::{Progress, Project, ProjectColumn, ProjectId, files, topic};

// ANCHOR: job
/// Writes the index of a project's scans: a line per file, its name and
/// its size.
#[derive(Debug, Serialize, Deserialize)]
pub struct IndexScans {
    pub project: ProjectId,
}

impl Job for IndexScans {
    const NAME: &'static str = "projects.index_scans";
    const EXCLUSIVE: bool = true;

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let query = Query::<Project>::new().filter(Project::id().eq(self.project));
        let Some(project) = ctx.db.first(&query).await? else {
            return Ok(()); // deleted since
        };
        let lines = index(ctx, project).await?;
        ctx.note(format!("{lines} scans indexed"));
        Ok(())
    }
}
// ANCHOR_END: job

/// Reads each scan, saying after each how far it is; then writes the
/// index and tells the project's owner.
async fn index(ctx: &JobCtx, mut project: Project) -> Result<i32, JobError> {
    let storage = ctx
        .service::<Storage>()
        .ok_or_else(|| JobError::new("no storage"))?;
    let folder = files::scans_folder(project.id);
    let mut lines = String::new();
    let mut keys = storage.keys(Some(&folder)).await?;
    keys.sort();
    for key in keys {
        let size = storage.get(&key).await?.map_or(0, |bytes| bytes.len());
        let name = key.rsplit('/').next().unwrap_or(&key);
        lines.push_str(&format!("{name}\t{size}\n"));
        project.indexed += 1;
        project.update(&ctx.db, &[ProjectColumn::Indexed]).await?;
        // ANCHOR: publish
        // From this process, `jobs-work`, to the requests of `serve`.
        let progress = Progress {
            done: project.indexed,
            of: project.scans,
        };
        ctx.publish(&topic(project.id), &progress).await?;
        // ANCHOR_END: publish
    }
    storage
        .put(&files::index_key(project.id), lines.as_bytes())
        .await?;
    tell(ctx, &project).await?;
    Ok(project.indexed)
}

/// Mails the project's owner, when they have an address.
async fn tell(ctx: &JobCtx, project: &Project) -> Result<(), JobError> {
    let query = Query::<Project>::new()
        .filter(Project::id().eq(project.id))
        .select((Project::owner().username(), Project::owner().email()));
    let owner = ctx.db.rows(&query).await?.into_iter().next();
    let Some((username, Some(email))) = owner else {
        return Ok(());
    };
    let mailer = ctx
        .service::<Mailer>()
        .ok_or_else(|| JobError::new("no mailer"))?;
    let values = serde_json::json!({ "username": username, "project": project.name });
    let message = mailer.message("project_indexed", values)?.to(&email);
    mailer.send(&ctx.db, message).await?;
    Ok(())
}
