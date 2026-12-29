//! The compile errors of `#[zeste::template]`, as doctests. Hidden from
//! the documentation; `tests/errors.rs` (in zeste) holds each to its
//! `// error:` comment, built with the feature `pages`.
//!
//! A file that is not beside the Rust file:
//!
//! ```compile_fail
//! # // features: pages
//! #[zeste::template("lst.html")]
//! struct BookList {
//!     title: String,
//! }
//! // error: `lst.html` is not beside src/
//! // error: a template named here is a file in the same folder
//! ```
//!
//! A file named otherwise than by a string:
//!
//! ```compile_fail
//! # // features: pages
//! const LIST: &str = "list.html";
//! #[zeste::template(LIST)]
//! struct BookList {
//!     title: String,
//! }
//! // error: `#[zeste::template("list.html")]` names its file: a string, relative to the folder of this Rust file
//! ```
//!
//! On a union:
//!
//! ```compile_fail
//! # // features: pages
//! #[zeste::template("lst.html")]
//! union Number {
//!     whole: u32,
//! }
//! // error: `#[zeste::template]` is on a struct or an enum: what askama renders
//! ```
