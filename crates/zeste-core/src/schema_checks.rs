//! The compile errors of `#[derive(JsonSchema)]`, the OpenAPI schema of a
//! struct or an enum of the application, as doctests: a baseline that
//! compiles, then each mistake. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
//!
//! ```
//! use zeste::JsonSchema;
//! use serde::Serialize;
//!
//! #[derive(Serialize, JsonSchema)]
//! pub struct Geocoded { pub lat: f64, pub lng: f64 }
//!
//! /// What `geolocate` answers.
//! #[derive(Serialize, JsonSchema)]
//! #[serde(rename_all = "camelCase")]
//! pub struct Geolocated {
//!     pub geocoder_name: String,
//!     #[serde(skip_serializing_if = "Option::is_none")]
//!     pub result: Option<Geocoded>,
//!     #[serde(flatten)]
//!     pub place: Geocoded,
//!     #[serde(serialize_with = "as_text")]
//!     #[schema(as = String)]
//!     pub count: i64,
//! }
//!
//! fn as_text<S: serde::Serializer>(n: &i64, s: S) -> Result<S::Ok, S::Error> {
//!     s.serialize_str(&n.to_string())
//! }
//!
//! #[derive(Serialize, JsonSchema)]
//! #[serde(tag = "kind")]
//! pub enum Answer { Empty, Place(Geocoded), Count { n: i64 } }
//!
//! #[derive(Serialize, JsonSchema)]
//! pub struct Envelope<D> { pub data: D, pub message: String }
//!
//! let mut components = zeste::api::openapi::Components::default();
//! <Envelope<Vec<Answer>> as JsonSchema>::schema(&mut components);
//! ```
//!
//! A field whose type has no schema (a struct with serde's derive only):
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize)]
//! pub struct Geocoded { pub lat: f64, pub lng: f64 }
//!
//! #[derive(Serialize, JsonSchema)]
//! pub struct Geolocated {
//!     pub result: Option<Geocoded>,
//!     // error: `Geocoded` has no JSON schema
//! }
//! ```
//!
//! A field written by a function, without saying what it sends:
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! # fn as_text<S: serde::Serializer>(n: &i64, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(&n.to_string()) }
//! #[derive(Serialize, JsonSchema)]
//! pub struct Counted {
//!     #[serde(serialize_with = "as_text")]
//!     pub count: i64,
//!     // error: `#[serde(serialize_with)]` writes this field as its function does, which the derive cannot read: say what it sends with `#[schema(as = Type)]`
//! }
//! ```
//!
//! What it says it sends has no schema either:
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! # fn as_text<S: serde::Serializer>(n: &i64, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(&n.to_string()) }
//! #[derive(Serialize, JsonSchema)]
//! pub struct Counted {
//!     #[serde(serialize_with = "as_text")]
//!     #[schema(as = std::time::Duration)]
//!     pub count: i64,
//!     // error: `std::time::Duration` has no JSON schema
//! }
//! ```
//!
//! A type that serde writes as another's (`remote`): the derive cannot see
//! what is sent.
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! # mod other { pub struct Duration { pub secs: u64 } }
//! #[derive(Serialize, JsonSchema)]
//! #[serde(remote = "other::Duration")]
//! pub struct DurationDef {
//!     pub secs: u64,
//! }
//! // error: `#[serde(remote)]`: the derive cannot see what is sent; implement `zeste::api::openapi::JsonSchema` by hand
//! ```
//!
//! A flattened field that is not an object: serde would refuse it when the
//! value is written.
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! pub struct Counted {
//!     pub name: String,
//!     #[serde(flatten)]
//!     pub count: i64,
//!     // error: `i64` is not sent as an object: its keys cannot be spread into another object
//! }
//! ```
//!
//! An internally tagged newtype variant that is not an object: serde puts
//! the tag among its keys.
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! #[serde(tag = "kind")]
//! pub enum Answer {
//!     Count(Vec<i64>),
//!     // error: `Vec<i64>` is not sent as an object: its keys cannot be spread into another object
//! }
//! ```
//!
//! An option of `#[schema(..)]` misspelt:
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! pub struct Counted {
//!     #[schema(descripton = "How many.")]
//!     pub count: i64,
//!     // error: unknown `#[schema(..)]` option `descripton` on a field: expected `as`, `description`, `max_length`, `min_length`, `min`, `max` or `format`
//! }
//! ```
//!
//! A length on a number, and bounds on what is not one:
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! pub struct Counted {
//!     #[schema(max_length = 3)]
//!     pub count: i64,
//!     // error: `i64` is not a text: `max_length`, `min_length` and the formats `email` and `uri` are a text's
//! }
//! ```
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! pub struct Asked {
//!     #[schema(min = 3)]
//!     pub urgent: bool,
//!     // error: `bool` is not a number: `min` and `max` are a number's
//! }
//! ```
//!
//! A format misspelt, which would check nothing, and an amount that is not a
//! number of cents:
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! pub struct Asked {
//!     #[schema(format = "emial")]
//!     pub email: String,
//!     // error: unknown format `emial`: expected `email`, `uri` (checked), or `money-cents` (an amount in cents, said to the screens)
//! }
//! ```
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! pub struct Bill {
//!     #[schema(format = "money-cents")]
//!     pub total: f64,
//!     // error: `f64` is not a whole number: an amount in `money-cents` is a number of cents
//! }
//! ```
//!
//! The same on a column, whose inputs and outputs take it:
//!
//! ```compile_fail
//! # use zeste::Model;
//! # use zeste::db::Id;
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "billing_bill")]
//! pub struct Bill {
//!     pub id: BillId,
//!     #[column(format = "email")]
//!     pub total: i64,
//!     // error: `i64` is not a text: `max_length`, `min_length` and the formats `email` and `uri` are a text's
//! }
//! ```
//!
//! Limits no value fits, and one nothing would check:
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! pub struct Named {
//!     #[schema(min_length = 10, max_length = 3)]
//!     pub name: String,
//!     // error: no value fits: the smallest allowed is larger than the largest
//! }
//! ```
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! # use serde::Serialize;
//! #[derive(Serialize, JsonSchema)]
//! #[serde(untagged)]
//! pub enum Answer {
//!     Count(i64),
//!     Text(#[schema(max_length = 3)] String),
//!     // error: serde does not say which variant of an `untagged` enum it read: this limit would not be checked; tag the enum, or check the value in the action
//! }
//! ```
//!
//! A union, which serde does not send either:
//!
//! ```compile_fail
//! # use zeste::JsonSchema;
//! #[derive(JsonSchema)]
//! pub union Bits { pub a: u32, pub b: f32 }
//! // error: a union has no JSON schema: derive `JsonSchema` on a struct or an enum
//! ```
