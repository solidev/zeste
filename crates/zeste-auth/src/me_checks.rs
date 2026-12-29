//! The compile errors of [`Auth::me`](crate::Auth::me), as doctests: a
//! baseline that compiles, then each mistake. Hidden from the
//! documentation; zeste's `tests/errors.rs` holds each to its `// error:`
//! comment.
//!
//! A serializer and an input of the plugin's user model:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::{Input, Serializer};
//! use zeste_auth::models::{User, UserId};
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = User)]
//! pub struct MeOut {
//!     pub id: Option<UserId>,
//!     pub email: Option<String>,
//! }
//!
//! #[derive(Debug, Input)]
//! #[input(model = User)]
//! pub struct MeIn {
//!     #[input(max_length = 254)]
//!     pub email: Option<String>,
//! }
//!
//! let _ = zeste_auth::Auth::<User>::new("secret").me::<MeOut, MeIn>();
//! ```
//!
//! A serializer of another model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Serializer};
//! use zeste_auth::models::{User, Group, GroupId};
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Group)]
//! pub struct GroupOut {
//!     pub id: Option<GroupId>,
//! }
//!
//! #[derive(Debug, Input)]
//! #[input(model = User)]
//! pub struct MeIn {
//!     #[input(max_length = 254)]
//!     pub email: Option<String>,
//! }
//!
//! let _ = zeste_auth::Auth::<User>::new("secret").me::<GroupOut, MeIn>();
//! // error: `.me::<Out, In>()` takes a serializer and an input of the user model `zeste_auth::models::User`, and this one's model is `zeste_auth::models::Group`
//! ```
//!
//! An input of another model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Input, Serializer};
//! use zeste_auth::models::{User, UserId, Group};
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = User)]
//! pub struct MeOut {
//!     pub id: Option<UserId>,
//! }
//!
//! #[derive(Debug, Input)]
//! #[input(model = Group)]
//! pub struct GroupIn {
//!     #[input(max_length = 150)]
//!     pub name: Option<String>,
//! }
//!
//! let _ = zeste_auth::Auth::<User>::new("secret").me::<MeOut, GroupIn>();
//! // error: `.me::<Out, In>()` takes a serializer and an input of the user model `zeste_auth::models::User`, and this one's model is `zeste_auth::models::Group`
//! ```
