//! Without zeste's feature `i18n`, translated fields and languages do
//! not compile, and say which feature to turn on. Built without it;
//! `tests/errors.rs` holds each block to its `// error:` comment.
//!
//! ```compile_fail
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! pub enum Lang { Fr, En, Es }
//! // error: translated fields and languages need zeste's feature `i18n`: `zeste = { version = "…", features = ["i18n"] }`
//! ```
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[zeste::i18n]
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article")]
//! pub struct Article {
//!     pub id: ArticleId,
//!     #[i18n]
//!     pub title: String,
//! }
//! // error: translated fields and languages need zeste's feature `i18n`: `zeste = { version = "…", features = ["i18n"] }`
//! ```
//!
//! An ordering by a translated name:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_article")]
//! # pub struct Article { pub id: ArticleId, pub title: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Article)]
//! # pub struct ArticleOut { pub id: Option<ArticleId> }
//! #[derive(Resource)]
//! #[resource(model = Article, path = "articles", out = ArticleOut)]
//! #[rule(anyone)]
//! #[ordering(by(id, i18n(title)))]
//! pub struct ArticleResource;
//! // error: translated fields and languages need zeste's feature `i18n`: `zeste = { version = "…", features = ["i18n"] }`
//! ```
