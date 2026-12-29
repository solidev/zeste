//! The compile errors of [`Auth::registration`](crate::Auth::registration),
//! as doctests: a baseline that compiles, then the mistake. Hidden from
//! the documentation; zeste's `tests/errors.rs` holds each to its
//! `// error:` comment.
//!
//! An input of the plugin's user model:
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::Input;
//! use zeste_auth::models::User;
//!
//! #[derive(Debug, Input)]
//! #[input(model = User)]
//! pub struct RegisterIn {
//!     #[input(max_length = 150)]
//!     pub username: Option<String>,
//!     #[input(max_length = 254)]
//!     pub email: Option<String>,
//! }
//!
//! let _ = zeste_auth::Auth::<User>::new("secret").registration::<RegisterIn>();
//! ```
//!
//! An input of another model:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::Input;
//! use zeste_auth::models::{User, Group};
//!
//! #[derive(Debug, Input)]
//! #[input(model = Group)]
//! pub struct GroupIn {
//!     #[input(max_length = 150)]
//!     pub name: Option<String>,
//! }
//!
//! let _ = zeste_auth::Auth::<User>::new("secret").registration::<GroupIn>();
//! // error: `.registration::<In>()` takes an input of the user model `zeste_auth::models::User`, and this one's model is `zeste_auth::models::Group`
//! ```
