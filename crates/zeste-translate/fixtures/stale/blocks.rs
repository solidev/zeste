//! A library's text that its list of its texts (`locale/<crate>.pot`)
//! does not have: the list is stale. Built by zeste's `tests/errors.rs` in
//! a library's project (this folder's `workspace.toml`), not as a
//! doctest.
//!
//! ```compile_fail
//! # // features: translate
//! # use zeste::translate::tr;
//! let _ = tr!(zeste::api::messages::English, "Hello");
//! // error: `Hello` is not in locale/zeste-errors.pot, the library's list of its texts: `zeste messages -p zeste-errors` writes it again
//! ```
