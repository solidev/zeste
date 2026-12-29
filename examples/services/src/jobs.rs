//! The jobs of the lab and their schedules, run by `jobs-work`.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use zeste::embed::FillVectors;
use zeste::jobs::{Job, JobCtx, JobError, Jobs};
use zeste::mail::SendMail;
use zeste::prelude::*;

use crate::articles::Article;
use crate::projects::IndexScans;

// ANCHOR: jobs
/// The plugin: each job the application runs, and when.
pub fn jobs() -> Result<Jobs, String> {
    Jobs::new()
        .job::<IndexScans>()
        .job::<SendMail>()
        .every("*/10 * * * *", FillVectors::default())?
        .every("7 7,13,20 * * *", ForgetImports { days: 30 })?
        .timezone("Europe/Paris")
}
// ANCHOR_END: jobs

/// Takes the mark `import:new` off the articles not changed for some days.
#[derive(Debug, Serialize, Deserialize)]
pub struct ForgetImports {
    pub days: i64,
}

impl Job for ForgetImports {
    const NAME: &'static str = "articles.forget_imports";

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let before = Timestamp::now() - SignedDuration::from_hours(24 * self.days);
        let marked = Query::<Article>::new()
            .filter(Article::updated().lt(before))
            .filter(Article::flags().contains(["import:new"]));
        let mut chunks = ctx.db.chunks(&marked, 500);
        while let Some(articles) = chunks.next().await? {
            for mut article in articles {
                article.flags.retain(|flag| flag != "import:new");
                article
                    .update(&ctx.db, &[crate::articles::ArticleColumn::Flags])
                    .await?;
            }
        }
        Ok(())
    }
}
