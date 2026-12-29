//! The compile errors of `tr!` under `translations = "strict"`: built by
//! zeste's `tests/errors.rs` in a project of their own (this folder's
//! `workspace.toml`, zeste-translate's `locale/`), not as
//! doctests (in zeste's workspace the translations are not strict).
//!
//! A text not translated into a language:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Pas dans les catalogues");
//! // error: `Pas dans les catalogues` is not translated into `en` (locale/en.po), and `translations = "strict"` asks for every translation
//! ```
