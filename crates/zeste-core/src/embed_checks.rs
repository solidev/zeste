//! The compile errors of `#[embed(..)]` and `#[embeddings(..)]` (zeste's
//! feature `embed`), as doctests; `tests/errors.rs` holds each to its
//! `// error:` comment, built with the features its `// features:`
//! comment names.

/// Vectors written in a column that is not a vector.
///
/// ```compile_fail
/// # // features: embed
/// # use zeste::prelude::*;
/// # use zeste::query::Value;
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_article")]
/// #[embed(text = ArticleText, into = label)]
/// pub struct Article { pub id: i64, pub label: String }
/// # #[derive(Debug, zeste::Row)]
/// # #[row(of = Article)]
/// # pub struct ArticleText { pub id: i64, pub label: String }
/// # impl zeste::embed::EmbedText for ArticleText {
/// #     type Model = Article;
/// #     fn key(&self) -> Value { self.id.into() }
/// #     fn text(&self) -> String { self.label.clone() }
/// # }
/// // error: `std::string::String` is not a vector column: `#[embed(..)]` writes in a `Vector` or a `HalfVec`
/// ```
pub mod into_text {}

/// An `#[embed]` that does not say its text.
///
/// ```compile_fail
/// # // features: embed
/// # use zeste::prelude::*;
/// # use zeste::db::types::Vector;
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_article")]
/// #[embed(into = embedding)]
/// pub struct Article { pub id: i64, #[column(sql = "vector(3)")] pub embedding: Option<Vector> }
/// // error: `#[embed]` says what its text is: `text = Row`, a `Row` of the model implementing `zeste::embed::EmbedText`
/// ```
pub mod no_text {}

/// A side table's `#[embed]` given an inline key.
///
/// ```compile_fail
/// # // features: embed
/// # use zeste::prelude::*;
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_article")]
/// #[embed(text = ArticleText, into = Embedding, by = article_id, kind = 1, model = name)]
/// pub struct Article { pub id: i64, pub name: String }
/// // error: a side table's `#[embed]` takes `by = column` and `kind = …`, and its columns are told by its `#[embeddings(..)]`, not `model` or `stored_text`
/// ```
pub mod side_with_model {}
