//! `zeste::behaviours` without the feature `behaviours`: the field groups
//! alone, which name the feature in their error.
//!
//! A model that includes one is told that, and no more: it has its columns.
//! (Here, and not with the models' checks: with the feature, it compiles.)
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[zeste::with_fields(zeste::behaviours::tracking, zeste::behaviours::flags)]
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article")]
//! pub struct Article {
//!     pub id: ArticleId,
//! }
//! pub fn latest() -> Query<Article> {
//!     Query::new().order_by([Article::created().desc()])
//! }
//! // error: `zeste::behaviours::tracking` needs zeste's feature `behaviours`: `zeste = { workspace = true, features = ["behaviours"] }`
//! // error: `zeste::behaviours::flags` needs zeste's feature `behaviours`: `zeste = { workspace = true, features = ["behaviours"] }`
//! ```

#[path = "behaviours/groups.rs"]
mod groups;

pub use groups::{content, flags, tracking};
