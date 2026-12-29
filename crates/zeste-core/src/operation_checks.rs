//! The compile errors of `#[resource(without(..))]`
//! ([`crate::api::operations`]), as doctests: a baseline that compiles,
//! then each mistake, which must not. Hidden from the documentation;
//! `cargo test --doc -p zeste` runs them.
//!
//! The baseline: update without create, nor destroy, and a rule naming what is left.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! # #[derive(Debug, Input)]
//! # #[input(model = Tag)]
//! # pub struct TagIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, input = TagIn, delete,
//!             without(create, destroy))]
//! #[rule(staff, actions(list, retrieve, update, partial_update))]
//! #[rule(superuser)]
//! pub struct TagResource;
//!
//! use zeste::api::Operations;
//! let operations = <TagResource as zeste::api::Resource>::OPERATIONS;
//! assert!(!operations.has(Operations::CREATE));
//! assert!(operations.has(Operations::PARTIAL_UPDATE));
//! ```
//!
//! A name that is not one of the six operations:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! # #[derive(Debug, Input)]
//! # #[input(model = Tag)]
//! # pub struct TagIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, input = TagIn, without(remove))]
//! #[rule(anyone)]
//! pub struct TagResource;
//! // error: `remove` is not an operation: `without(..)` takes list, retrieve, create, update, partial_update or destroy
//! ```
//!
//! `destroy` taken from a resource that has no `delete`:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! # #[derive(Debug, Input)]
//! # #[input(model = Tag)]
//! # pub struct TagIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, input = TagIn, without(destroy))]
//! #[rule(anyone)]
//! pub struct TagResource;
//! // error: `TagResource` has no `delete`: it has no destroy to take away
//! ```
//!
//! A write taken from a resource that has no input:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! # #[derive(Debug, Input)]
//! # #[input(model = Tag)]
//! # pub struct TagIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, without(create))]
//! #[rule(anyone)]
//! pub struct TagResource;
//! // error: `TagResource` has no `input`: it has no create to take away
//! ```
//!
//! An input that no operation uses any more:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! # #[derive(Debug, Input)]
//! # #[input(model = Tag)]
//! # pub struct TagIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, input = TagIn,
//!             without(create, update, partial_update))]
//! #[rule(anyone)]
//! pub struct TagResource;
//! // error: `TagResource`'s input is used by no operation: `without(..)` takes away create, update and partial_update. Remove `input`, or keep one of them
//! ```
//!
//! A rule naming an operation taken away:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_tag")]
//! # pub struct Tag { pub id: i64, pub name: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Tag)]
//! # pub struct TagOut { pub id: Option<i64> }
//! # #[derive(Debug, Input)]
//! # #[input(model = Tag)]
//! # pub struct TagIn { pub name: Option<String> }
//! #[derive(Resource)]
//! #[resource(model = Tag, path = "tags", out = TagOut, input = TagIn, without(create))]
//! #[rule(staff, actions(list, create))]
//! pub struct TagResource;
//! // error: a rule of `TagResource` names `create`, which `without(..)` takes away
//! ```
//!
//! A validation error on a field of an input, by the enum its derive
//! writes (the names are those the request gives: `book`, not `book_id`):
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::Input;
//! # use zeste::api::{ApiError, FieldName as _};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_loan")]
//! # pub struct Loan { pub id: i64, pub book_id: i64, pub days: i32 }
//! #[derive(Debug, Input)]
//! #[input(model = Loan)]
//! pub struct LoanIn {
//!     #[input(name = "book")]
//!     pub book_id: Option<i64>,
//!     pub days: Option<i32>,
//! }
//!
//! let refused = ApiError::field(LoanInField::Book, "This book is already lent.");
//! assert_eq!(LoanInField::Book.field_name(), "book");
//! ```
//!
//! On a field the input does not have:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Input;
//! # use zeste::api::ApiError;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_loan")]
//! # pub struct Loan { pub id: i64, pub book_id: i64, pub days: i32 }
//! # #[derive(Debug, Input)]
//! # #[input(model = Loan)]
//! # pub struct LoanIn { #[input(name = "book")] pub book_id: Option<i64>, pub days: Option<i32> }
//! let refused = ApiError::field(LoanInField::Boook, "This book is already lent.");
//! // The compiler's own words, which name the variant that is close.
//! // error: named `Boook` found for enum `LoanInField`
//! ```
//!
//! On a name given as text:
//!
//! ```compile_fail
//! # use zeste::api::ApiError;
//! let refused = ApiError::field("boook", "This book is already lent.");
//! // error: `&str` is not a field of an input
//! ```
//!
//! An input's key, whose target is the one the model's column says:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::Input;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_book")]
//! # pub struct Book { pub id: i64 }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_loan")]
//! # pub struct Loan { pub id: i64, #[fk(Book, on_delete = cascade)] pub book_id: i64, pub days: i32 }
//! #[derive(Debug, Input)]
//! #[input(model = Loan)]
//! pub struct LoanIn {
//!     #[input(name = "book", fk)]
//!     pub book_id: Option<i64>,
//!     pub days: Option<i32>,
//! }
//!
//! use zeste::api::Input as _;
//! let keys = LoanIn::foreign_keys();
//! assert_eq!((keys[0].field, keys[0].table, keys[0].pk), ("book", "t_book", "id"));
//! ```
//!
//! On a column that is not a key:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Input;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_loan")]
//! # pub struct Loan { pub id: i64, pub book_id: i64, pub days: i32 }
//! #[derive(Debug, Input)]
//! #[input(model = Loan)]
//! pub struct LoanIn {
//!     #[input(fk)]
//!     pub days: Option<i32>,
//! }
//! // error: `#[input(fk)]` on `days`: the column `days` of the input's model is not a key (`#[fk(..)]`); say the model it points to, `fk = Model`
//! ```
//!
//! A lookup field (`#[resource(lookup = ..)]`) that is not a text: a URL's
//! segment is compared with a slug, a code.
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_book")]
//! # pub struct Book { pub id: i64, pub number: i32 }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Book)]
//! # pub struct BookOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Book, path = "books", out = BookOut, lookup = number)]
//! #[rule(anyone)]
//! pub struct Books;
//! // error: `lookup = ..` names a text field (a slug, a code): this one is `i32`
//! ```
