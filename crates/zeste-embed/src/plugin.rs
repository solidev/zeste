//! The plugin: [`Embeddings`](super::Embeddings) installs its variables,
//! the command `embed`, and itself as the service; and [`FillVectors`],
//! the job that fills the vectors (feature `jobs`).

use super::Embeddings;
use zeste::api::{CommandInput, Plugin, Setup};

impl Plugin for Embeddings {
    fn install(self, setup: &mut Setup<'_>) {
        setup.variables(&["ZESTE_EMBED_URL", "ZESTE_EMBED_KEY"]);
        let embeddings = self.clone();
        setup.command(
            "embed",
            "fill the vectors of the models' #[embed(..)]: those missing, made from another text \
             or by another model (--force: every one); names after the options: only those",
            move |cmd: CommandInput| {
                let embeddings = embeddings.clone();
                async move {
                    let db = cmd.db()?;
                    let force = cmd.args.iter().any(|a| a == "--force");
                    let only: Vec<String> = cmd
                        .args
                        .iter()
                        .filter(|a| !a.starts_with("--"))
                        .cloned()
                        .collect();
                    let filled = embeddings
                        .fill_all(&db, &only, force)
                        .await
                        .map_err(|e| e.to_string())?;
                    for (name, filled) in filled {
                        println!(
                            "{name}: {} rows read, {} embedded",
                            filled.read, filled.embedded
                        );
                    }
                    Ok(())
                }
            },
        );
        // What `semantic(..)` on a resource makes a searched text's
        // vector with.
        let searching = self.clone();
        setup.service(zeste::api::resource::semantic::QueryEmbedder(
            std::sync::Arc::new(move |text: String| {
                let embeddings = searching.clone();
                Box::pin(async move {
                    let vector = embeddings
                        .embed_one(&text)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(vector.0)
                })
            }),
        ));
        setup.service(self);
    }
}

/// The job that fills the vectors (`Jobs::new().job::<FillVectors>()`,
/// scheduled or queued): those named, or all. One fill at a time; a fill
/// queued while the same one waits is absorbed by it.
#[cfg(feature = "jobs")]
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FillVectors {
    /// The vectors to fill (`catalog_article.embedding`); all when empty.
    #[serde(default)]
    pub only: Vec<String>,
    /// Every row embedded again.
    #[serde(default)]
    pub force: bool,
}

#[cfg(feature = "jobs")]
impl zeste_jobs::Job for FillVectors {
    const NAME: &'static str = "zeste.embed";
    const RETRIES: u32 = 3;
    /// Two fills at once would embed the same rows twice, and pay twice.
    const EXCLUSIVE: bool = true;

    /// A fill of the same vectors queued while one waits: one fill.
    fn dedupe(&self) -> zeste_jobs::Dedupe {
        zeste_jobs::Dedupe::Args
    }

    async fn run(self, ctx: &zeste_jobs::JobCtx) -> Result<(), zeste_jobs::JobError> {
        let embeddings = ctx.service::<Embeddings>().ok_or_else(|| {
            zeste_jobs::JobError::new("no embeddings: .with(Embeddings::from_env()?)")
        })?;
        let filled = embeddings
            .fill_all(&ctx.db, &self.only, self.force)
            .await
            .map_err(|e| zeste_jobs::JobError::new(e.to_string()))?;
        for (name, filled) in filled {
            ctx.note(format!(
                "{name}: {} read, {} embedded",
                filled.read, filled.embedded
            ));
        }
        Ok(())
    }
}
