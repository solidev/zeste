//! The compile errors of full-text search on a stored `tsvector`
//! (`zeste::query::text_search`, the search modes `stored` and
//! `full_text("config")`), as doctests: a baseline that compiles, then
//! each mistake, which must not. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
//!
//! The baseline: a generated vector, its GIN index, a resource searching
//! it in French and its label on the fly.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::db::types::TsVector;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article")]
//! #[index(gin(search))]
//! pub struct Article {
//!     pub id: i64,
//!     pub label: String,
//!     #[column(sql = "tsvector", generated = "to_tsvector('french', label)")]
//!     pub search: TsVector,
//! }
//! #[zeste::serializer(model = Article, fields(id, label))]
//! pub struct ArticleOut {}
//! #[derive(zeste::Resource)]
//! #[resource(model = Article, path = "articles", out = ArticleOut)]
//! #[rule(anyone)]
//! #[search(Article::search(), stored("french"))]
//! #[search(Article::label(), full_text("french"))]
//! pub struct ArticleResource;
//! ```

/// A stored search mode on a text column: its vector is made on the fly
/// by `full_text`.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_article")]
/// # pub struct Article { pub id: i64, pub label: String }
/// # #[zeste::serializer(model = Article, fields(id, label))]
/// # pub struct ArticleOut {}
/// #[derive(zeste::Resource)]
/// #[resource(model = Article, path = "articles", out = ArticleOut)]
/// #[rule(anyone)]
/// #[search(Article::label(), stored("french"))]
/// pub struct ArticleResource;
/// // error: `std::string::String` is not a `tsvector`: a stored search mode reads a `TsVector` column
/// ```
pub mod stored_on_text {}

/// A configuration given to a mode that is not a full-text one.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_article")]
/// # pub struct Article { pub id: i64, pub label: String }
/// # #[zeste::serializer(model = Article, fields(id, label))]
/// # pub struct ArticleOut {}
/// #[derive(zeste::Resource)]
/// #[resource(model = Article, path = "articles", out = ArticleOut)]
/// #[rule(anyone)]
/// #[search(Article::label(), contains("french"))]
/// pub struct ArticleResource;
/// // error: a text search configuration is for `full_text`, `unaccent_full_text` and `stored`
/// ```
pub mod config_on_contains {}

/// A search of a column that is not a text: PostgreSQL would refuse the
/// statement, at the first `?search=`.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_article")]
/// # pub struct Article { pub id: i64, pub label: String, pub pages: i32 }
/// # #[zeste::serializer(model = Article, fields(id, label))]
/// # pub struct ArticleOut {}
/// #[derive(zeste::Resource)]
/// #[resource(model = Article, path = "articles", out = ArticleOut)]
/// #[rule(anyone)]
/// #[search(Article::pages())]
/// pub struct ArticleResource;
/// // error: `i32` is not a text: `#[search(..)]` looks into a text column
/// ```
pub mod search_on_a_number {}

/// A GIN index on a column the model does not have.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_article")]
/// #[index(gin(serch))]
/// pub struct Article { pub id: i64, pub label: String }
/// // error: the model has no column `serch`
/// ```
pub mod gin_unknown_column {}
