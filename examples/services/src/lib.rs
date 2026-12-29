//! A lab that scans documents: its projects, their scans, the photos and
//! the articles it publishes; and zeste's plugins, each a line of
//! `plugins`.
//!
//! ```text
//! src/
//!   accounts/    the lab's own users and groups, what zeste-auth reads
//!   projects/    scans sent and indexed by a job, its progress pushed
//!   photos/      an image column, its size read, resized copies
//!   articles/    zeste's behaviours, vectors, the nearest articles
//!   jobs.rs      the jobs and their schedules
//!   main.rs      the command line: `serve`, `jobs-work`…
//! templates/mail/  the mails
//! ```
//!
//! Every plugin's settings come from the environment, with a default to
//! try the example on: mail to the console, files in `./media`, a cache in
//! memory, vectors made of the texts' hashes.

pub mod accounts;
pub mod articles;
pub mod jobs;
pub mod photos;
pub mod projects;

use std::time::Duration;

use zeste::api::Api;
use zeste::embed::{Embeddings, Fake};
use zeste::storage::Storage;

/// The migrations of the lab's tables: the accounts first, that others
/// point to; `vector`, for the articles' embeddings.
fn migrations() -> zeste::migrations::Domain {
    let mut tables = accounts::schema();
    tables.extend(projects::schema());
    tables.extend(photos::schema());
    tables.extend(articles::schema());
    zeste::migrations::domain!("lab", tables).extension("vector")
}

/// The lab's API.
fn api() -> Api {
    Api::new("lab")
        .resource::<projects::ProjectResource>()
        .resource::<photos::PhotoResource>()
        .resource::<articles::ArticleResource>()
}

/// The application, its files where `ZESTE_STORAGE` says.
pub fn app() -> zeste::Application {
    // ANCHOR: storage
    let storage = Storage::from_env().expect("ZESTE_STORAGE");
    // ANCHOR_END: storage
    app_with(storage)
}

/// The application with this storage: a test's.
pub fn app_with(storage: Storage) -> zeste::Application {
    let app = zeste::Application::new("The lab", env!("CARGO_PKG_VERSION"))
        .models(migrations())
        .api(api());
    plugins(app, storage).expect("the plugins' settings")
}

/// The plugins, each asked for: none is needed by the others but where it
/// says so.
fn plugins(app: zeste::Application, storage: Storage) -> Result<zeste::Application, String> {
    let app = app
        // ANCHOR: metrics
        // For Prometheus, at /metrics.
        .with(zeste::metrics::Metrics::new())
        // ANCHOR_END: metrics
        // ANCHOR: health
        // /status and /ready, with the checks of the plugins below.
        .with(zeste::health::Health::new())
        // ANCHOR_END: health
        // ANCHOR: audit
        // Every call but the reads of the articles, into `zeste_audit`.
        .with(zeste::audit::Audit::new().skip_reads::<articles::ArticleResource>())
        // ANCHOR_END: audit
        // ANCHOR: cache
        // The articles' answers, kept a minute.
        .with(
            zeste::cache::Cache::memory()
                .resource::<articles::ArticleResource>(Duration::from_secs(60)),
        )
        // ANCHOR_END: cache
        // ANCHOR: with-storage
        // The scans and the photos, resized copies on request.
        .with(storage.sizes(zeste::images::Sizes::new()))
        // ANCHOR_END: with-storage
        // ANCHOR: events
        .with(zeste::events::Events::new())
        // ANCHOR_END: events
        // ANCHOR: docs
        // /docs (Scalar) and /openapi.json.
        .with(zeste::docs::Docs::from_env()?)
        // ANCHOR_END: docs
        // ANCHOR: mail
        .with(
            zeste::mail::Mailer::from_env()?
                .from("The lab <noreply@lab.example>")
                .templates_dir(MAILS)?,
        )
        // ANCHOR_END: mail
        // ANCHOR: auth
        .with(accounts::auth())
        // ANCHOR_END: auth
        .with(embeddings().filling::<articles::Article>());
    Ok(app.with(jobs::jobs()?))
}

/// The folder of the mails' templates.
const MAILS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/templates/mail");

/// The embedding model of `ZESTE_EMBED_URL`; without it, vectors made of
/// the texts' hashes: the same text has the same vector, nothing more.
// ANCHOR: embed
fn embeddings() -> Embeddings {
    Embeddings::from_env().unwrap_or_else(|_| Embeddings::new(Fake::new(8)))
}
// ANCHOR_END: embed
