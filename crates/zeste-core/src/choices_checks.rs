//! The compile errors of `#[derive(TextChoices)]` and of a column whose
//! values are choices, as doctests: a baseline that compiles, then each
//! mistake, which must not. Hidden from the documentation; `cargo test
//! --doc -p zeste` runs them, and `tests/errors.rs` holds each to its
//! `// error:` comment.
//!
//! The baseline: the choices of a column, the model, a comparison.
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
//! pub enum Status {
//!     #[default]
//!     #[choice("booked", "Booked")]
//!     Booked,
//!     #[choice("cancelled", "Cancelled")]
//!     Cancelled,
//! }
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_reservation")]
//! pub struct Reservation {
//!     pub id: i64,
//!     #[column(max_length = 10, db_default = "'booked'")]
//!     pub status: Status,
//! }
//!
//! let kept = Query::<Reservation>::new().filter(Reservation::status().ne(Status::Cancelled));
//! assert_eq!(Status::Cancelled.label(), "Cancelled");
//! ```
//!
//! A value that is not a choice, compared with the column: it compiled
//! when the column was a text, and matched nothing.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::TextChoices;
//! # #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
//! # pub enum Status {
//! #     #[default]
//! #     #[choice("booked", "Booked")]
//! #     Booked,
//! #     #[choice("cancelled", "Cancelled")]
//! #     Cancelled,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_reservation")]
//! # pub struct Reservation {
//! #     pub id: i64,
//! #     #[column(max_length = 10)]
//! #     pub status: Status,
//! # }
//! let booked = Query::<Reservation>::new().filter(Reservation::status().eq("bookd"));
//! // error: column cannot be compared with `&str`
//! ```
//!
//! A list of choices compared with a text: `overlaps` and `contains` take
//! the column's choices.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::TextChoices;
//! # #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TextChoices)]
//! # pub enum Tag {
//! #     #[default]
//! #     #[choice("red", "Red")]
//! #     Red,
//! # }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tagged")]
//! # pub struct Tagged {
//! #     pub id: i64,
//! #     #[column(max_length = 10)]
//! #     pub tags: Vec<Tag>,
//! # }
//! let red = Query::<Tagged>::new().filter(Tagged::tags().overlaps(["red"]));
//! // error: an array of `Tag` is compared with its choices, not with `&str`
//! ```
//!
//! A variant that says no value:
//!
//! ```compile_fail
//! use zeste::TextChoices;
//!
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, TextChoices)]
//! pub enum Status {
//!     #[choice("booked", "Booked")]
//!     Booked,
//!     Cancelled,
//! }
//! // error: a choice says its value: #[choice("value", "Label")] (the label is optional), or #[choice(other)] on the variant that keeps the other values
//! ```
//!
//! Two choices of the same value:
//!
//! ```compile_fail
//! use zeste::TextChoices;
//!
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, TextChoices)]
//! pub enum Status {
//!     #[choice("booked", "Booked")]
//!     Booked,
//!     #[choice("booked", "Reserved")]
//!     Reserved,
//! }
//! // error: two choices of `Status` have the same value
//! ```
//!
//! The variant that keeps the other values, without a place for them:
//!
//! ```compile_fail
//! use zeste::TextChoices;
//!
//! #[derive(Debug, Clone, PartialEq, Eq, TextChoices)]
//! pub enum Status {
//!     #[choice("booked", "Booked")]
//!     Booked,
//!     #[choice(other)]
//!     Other,
//! }
//! // error: the variant that keeps the other values holds them: `Other(String)`
//! ```
//!
//! A word after the label that is not its context:
//!
//! ```compile_fail
//! use zeste::TextChoices;
//!
//! #[derive(Debug, Clone, PartialEq, Eq, TextChoices)]
//! pub enum Status {
//!     #[choice("booked", "Booked", context = "booking")]
//!     Booked,
//! }
//! // error: after a choice's label, `ctx = "…"`: the label's context in the crate's catalogue
//! ```
