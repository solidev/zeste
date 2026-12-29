//! The compile errors of `libraries!()`: an application's translation of
//! a library's text that names a value the text does not give (this
//! folder's `locale/zeste-api/es.po`). Built by zeste's `tests/errors.rs`,
//! not as a doctest.
//!
//! ```compile_fail
//! # // features: translate
//! let _ = zeste::translate::libraries!();
//! // error: locale/zeste-api/es.po, line 5: `{where}` is not a value of `Not found.`: a translation names its text's values
//! ```
