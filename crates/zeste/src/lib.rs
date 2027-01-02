//! zeste: a framework for REST APIs on PostgreSQL, for people who know
//! Django and Django REST framework.
//!
//! Facade: an application depends on `zeste`, not on the internal crates;
//! it re-exports `zeste-core` (and, behind their features, the plugin
//! crates).
//!
//! # Plugins
//!
//! What an application asks for (`Application::with`), each behind the
//! feature of its name, none needed:
//!
//! - [`metrics`] (`metrics`): Prometheus series of the calls and the
//!   statements, at `/metrics`;
//! - [`cache`] (`cache`, `cache-redis`): a store, and the answers of
//!   resources, made stale by the writes, with `ETag` and 304;
//! - [`audit`] (`audit`): an entry per call, written in batches;
//! - [`export`] (`xlsx`): lists exported as xlsx (CSV is in `zeste::api::export`);
//! - [`health`] (`health`): `/status` and `/ready`, with every plugin's checks;
//! - [`jobs`] (`jobs`): scheduled and queued jobs, on PostgreSQL;
//! - [`mail`] (`mail`, `mail-smtp`, `mail-mailgun`): mail through a transport, its events;
//! - [`storage`] (`storage`, `storage-s3`): files on a disk or in S3;
//! - [`behaviours`] (`behaviours`, `markdown`): tracking, flags, markdown;
//! - [`images`] (`images`): an image's size read on upload, galleries,
//!   logos, resized copies;
//! - [`translate`] (`translate`): texts and messages from each crate's
//!   `locale/<code>.po`, read when it compiles; `zeste messages`.
//!
//! Writing one: [`api::plugin`].
//!
//! # Scoped models
//!
//! Some tables hold rows most code must not read: bills not yet integrated,
//! drafts, soft-deleted objects. Django hides them behind a default manager,
//! and a query then filters without saying so. In zeste such a model is
//! `scoped`: it has no default query, and each use names what it reads.
//!
//! ```
//! use zeste::prelude::*;
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "sales_bill", scoped)]
//! pub struct Bill {
//!     pub id: BillId,
//!     pub status: String,
//! }
//!
//! impl Bill {
//!     pub fn integrated() -> Query<Bill> {
//!         Query::all().filter(Bill::status().eq("OK"))
//!     }
//! }
//!
//! // A scope, or every row, said explicitly.
//! let integrated = Bill::integrated().filter(Bill::id().gt(10));
//! let every_row = Query::<Bill>::all();
//! # let _ = (integrated, every_row);
//! ```
//!
//! The unqualified form does not compile:
//!
//! ```compile_fail
//! use zeste::prelude::*;
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "sales_bill", scoped)]
//! pub struct Bill {
//!     pub id: BillId,
//! }
//!
//! let bills = Query::<Bill>::new(); // error: `Bill` is a scoped model
//! ```

#![warn(missing_docs)]

#[doc(inline)]
pub use zeste_core::*;

/// Migrations: each domain's schema, change after change. Named again:
/// the documentation does not inline a module a glob re-exports from a
/// third crate.
#[cfg(feature = "postgres")]
#[doc(inline)]
pub use zeste_core::migrations;

/// The audit log (feature `audit`): the crate `zeste-audit`.
#[cfg(feature = "audit")]
#[doc(inline)]
pub use zeste_audit as audit;

/// The API's documentation served (feature `docs`): the crate `zeste-docs`.
#[cfg(feature = "docs")]
#[doc(inline)]
pub use zeste_docs as docs;

/// Metrics for Prometheus (feature `metrics`): the crate `zeste-metrics`.
#[cfg(feature = "metrics")]
#[doc(inline)]
pub use zeste_metrics as metrics;

/// Jobs, scheduled and queued, on PostgreSQL (feature `jobs`): the crate
/// `zeste-jobs`.
#[cfg(feature = "jobs")]
#[doc(inline)]
pub use zeste_jobs as jobs;

/// Mail (features `mail`, `mail-smtp`, `mail-mailgun`): the crate
/// `zeste-mail`.
#[cfg(feature = "mail")]
#[doc(inline)]
pub use zeste_mail as mail;

/// Events between processes, pushed to the browser (feature `events`):
/// the crate `zeste-events`.
#[cfg(feature = "events")]
#[doc(inline)]
pub use zeste_events as events;

/// Embeddings (features `embed`, `embed-openai`): the crate `zeste-embed`.
#[cfg(feature = "embed")]
#[doc(inline)]
pub use zeste_embed as embed;

/// Files on a disk or in S3 (features `storage`, `storage-s3`): the crate
/// `zeste-storage`.
#[cfg(feature = "storage")]
#[doc(inline)]
pub use zeste_storage as storage;

/// Images (feature `images`): the crate `zeste-images`.
#[cfg(feature = "images")]
#[doc(inline)]
pub use zeste_images as images;

/// A cache (features `cache`, `cache-redis`): the crate `zeste-cache`.
#[cfg(feature = "cache")]
#[doc(inline)]
pub use zeste_cache as cache;

/// HTML pages (features `pages`, `embedded-assets`): the crate
/// `zeste-pages`.
#[cfg(feature = "pages")]
#[doc(inline)]
pub use zeste_pages as pages;

/// An askama template beside the Rust file that names it:
/// `#[zeste::template("list.html")]` (feature `pages`; book: "Where
/// templates live").
#[cfg(feature = "pages")]
pub use zeste_pages::template;

/// The models drawn (feature `diagram`): the crate `zeste-diagram`.
#[cfg(feature = "diagram")]
#[doc(inline)]
pub use zeste_diagram as diagram;

/// Tables written by people, kept in a JSON column (feature `table`): the
/// crate `zeste-table`.
#[cfg(feature = "table")]
#[doc(inline)]
pub use zeste_table as table;

// The application's command line, with the plugin crates' commands.
#[cfg(feature = "cli")]
pub mod cli;

/// Translations: `tr!`, the catalogues (`locale/<code>.po`) read when
/// the code compiles. Feature `translate`; book: "Translations".
#[cfg(feature = "translate")]
#[doc(inline)]
pub use zeste_translate as translate;

/// Django's formats and time zones (feature `django`): the crate
/// `zeste-django`.
#[cfg(feature = "django")]
#[doc(inline)]
pub use zeste_django as django;

/// Everything a models or filters module imports in one go: zeste-core's,
/// and the plugin crates' traits.
pub mod prelude {
    pub use zeste_core::prelude::*;
    /// `ctx.publish(..)` and `ctx.events(..)` (feature `events`).
    #[cfg(feature = "events")]
    pub use zeste_events::Publish as _;
}

/// Tests: zeste-core's, and the plugin crates' methods on a test.
#[cfg(feature = "postgres")]
pub mod testing {
    pub use zeste_core::testing::*;

    /// The plugins' traits on a test, brought into a `#[zeste::test]`'s
    /// body: `t.mail()`, `t.jobs()`.
    #[doc(hidden)]
    pub mod __plugins {
        #[cfg(all(feature = "testing", feature = "jobs"))]
        pub use zeste_jobs::JobsTest as _;
        #[cfg(all(feature = "testing", feature = "mail"))]
        pub use zeste_mail::MailTest as _;
    }
    #[cfg(all(feature = "testing", feature = "jobs"))]
    pub use zeste_jobs::TestJobs;
}
