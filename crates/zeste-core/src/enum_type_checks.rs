//! The compile errors of `#[derive(EnumType)]` and of a column whose type
//! zeste does not know, as doctests: a baseline that compiles, then each
//! mistake, which must not. Hidden from the documentation; `cargo test
//! --doc -p zeste` runs them, and `tests/errors.rs` holds each to its
//! `// error:` comment.
//!
//! The baseline: a PostgreSQL enumerated type, its column, an array of
//! it, a comparison.
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, EnumType)]
//! pub enum RecordStatus {
//!     #[default]
//!     #[choice("OK", "Actif")]
//!     Ok,
//!     #[choice("KO", "Inactif")]
//!     Ko,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_record")]
//! pub struct Record {
//!     pub id: i64,
//!     pub status: RecordStatus,
//!     pub history: Vec<RecordStatus>,
//! }
//!
//! let kept = Query::<Record>::new().filter(Record::status().ne(RecordStatus::Ko));
//! assert_eq!(<RecordStatus as EnumType>::NAME, "record_status");
//! ```
//!
//! A variant that keeps the other values: the database refuses them.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, PartialEq, Eq, EnumType)]
//! pub enum RecordStatus {
//!     #[choice("OK", "Actif")]
//!     Ok,
//!     #[choice(other)]
//!     Other(String),
//! }
//! // error: a PostgreSQL enumerated type holds only its labels: no variant keeps other values
//! ```
//!
//! A label longer than PostgreSQL keeps.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, EnumType)]
//! pub enum Long {
//!     #[choice("a_label_that_is_much_longer_than_the_sixty_three_bytes_postgresql_keeps")]
//!     Long,
//! }
//! // error: a label of a PostgreSQL enumerated type is 63 bytes at most
//! ```
//!
//! A name that is not a plain lower-case identifier.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, EnumType)]
//! #[enum_type(name = "Record Status")]
//! pub enum RecordStatus {
//!     Ok,
//! }
//! // error: the name of an enumerated type is a lower-case identifier of 63 bytes at most
//! ```
//!
//! A column of an enum of choices without its length: a text of how many
//! characters, or an enumerated type? (A type that is no column type at
//! all is told more: it is read and written too.)
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
//! pub enum Cover {
//!     #[default]
//!     #[choice("soft", "Soft")]
//!     Soft,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_book")]
//! pub struct Book {
//!     pub id: i64,
//!     pub cover: Cover,
//! }
//! // error: cannot tell the SQL type of `Cover`
//! ```
