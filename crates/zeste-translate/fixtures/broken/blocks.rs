//! A `.po` that does not parse (this folder's `locale/en.po`, its line 6
//! a string not closed): built by zeste's `tests/errors.rs` in a project
//! of its own, not as a doctest.
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Ingrédients");
//! // error: locale/en.po, line 6: `"Ingredients` is not a quoted string
//! ```
