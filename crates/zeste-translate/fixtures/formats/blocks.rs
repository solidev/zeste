//! An application's translation of a library's text that writes a value
//! in another format than the text does (this folder's
//! `locale/a-library/es.po`: `{n}` for `{n:>3}`): the library formats
//! the value, so a translation keeps its format. Built by zeste's
//! `tests/errors.rs`, not as a doctest.
//!
//! ```compile_fail
//! # // features: translate
//! let _ = zeste::translate::libraries!();
//! // error: locale/a-library/es.po, line 5: `{n}` is written `{n:>3}` in `{n:>3} left`: a translation keeps its text's format
//! ```
