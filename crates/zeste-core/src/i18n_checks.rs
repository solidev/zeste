//! The compile errors of translated fields (`#[i18n]`) and of the
//! application's languages, as doctests: a baseline that compiles, then
//! each mistake. Hidden from the documentation; `tests/errors.rs` holds
//! each to its `// error:` comment, built with the feature `i18n`. zeste's workspace says `languages =
//! ["fr", "en", "es"]`.
//!
//! The baseline:
//!
//! ```
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! pub enum Lang { Fr, En, Es }
//! ```
//!
//! The enum's variants out of the list's order:
//!
//! ```compile_fail
//! # // features: i18n
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! pub enum Lang { En, Fr, Es }
//! // error: `Lang` says the languages En, Fr, Es, and the workspace's Cargo.toml `Fr, En, Es`
//! ```
//!
//! A language missing (one added to the list, the enum not told):
//!
//! ```compile_fail
//! # // features: i18n
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! pub enum Lang { Fr, En }
//! // error: `Lang` says the languages Fr, En, and the workspace's Cargo.toml `Fr, En, Es`
//! ```
//!
//! A language that is not a unit variant:
//!
//! ```compile_fail
//! # // features: i18n
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! pub enum Lang { Fr, En(u8), Es }
//! // error: a language is a variant without fields
//! ```
//!
//! A translated field without `#[zeste::i18n]` on the struct (or with it
//! below the derives):
//!
//! ```compile_fail
//! # // features: i18n
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article")]
//! pub struct Article {
//!     pub id: i64,
//!     #[i18n]
//!     pub title: String,
//! }
//! // error: `#[i18n]` on `title` needs `#[zeste::i18n]` on the model's struct, above its derives
//! ```
//!
//! A translated field that is not a text:
//!
//! ```compile_fail
//! # // features: i18n
//! # use zeste::prelude::*;
//! #[zeste::i18n]
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article")]
//! pub struct Article {
//!     pub id: i64,
//!     #[i18n]
//!     pub price: i32,
//! }
//! // error: `#[i18n]` is for text fields: `price` is a `i32`
//! ```
//!
//! `#[zeste::i18n]` on a model without a translated field:
//!
//! ```compile_fail
//! # // features: i18n
//! # use zeste::prelude::*;
//! #[zeste::i18n]
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article")]
//! pub struct Article {
//!     pub id: i64,
//!     pub title: String,
//! }
//! // error: `#[zeste::i18n]` translates the fields marked `#[i18n]`: none is
//! ```
//!
//! The translated model, read with the application's languages:
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! #[zeste::i18n]
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_article")]
//! pub struct Article {
//!     pub id: ArticleId,
//!     #[i18n]
//!     pub title: String,
//! }
//! fn title(article: &Article) -> &str {
//!     article.title(Lang::En)
//! }
//! let _ = Query::<Article>::new().filter(Article::i18n().title(Lang::En).eq("Talc"));
//! ```
