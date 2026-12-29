//! The compile errors of permissions per object (`#[derive(Levels)]`,
//! `#[model(grants(..))]`), as doctests: a baseline that compiles, then
//! each mistake. Hidden from the documentation; `tests/errors.rs` holds
//! each to its `// error:` comment.
//!
//! The baseline: levels, each bringing the next.
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! #[levels(implies(Owner => [Write], Write => [Read]))]
//! pub enum FolderLevel { Owner, Write, Read }
//! ```
//!
//! Levels that go round:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! #[levels(implies(Owner => [Write], Write => [Read], Read => [Owner]))]
//! pub enum FolderLevel { Owner, Write, Read }
//! // error: the levels of `FolderLevel` go round: `Owner` → `Write` → `Read` → `Owner`; a level brings those below it, never itself back
//! ```
//!
//! A name that is no level:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! #[levels(implies(Owner => [Writ]))]
//! pub enum FolderLevel { Owner, Write, Read }
//! // error: `Writ` is not a level of `FolderLevel`
//! ```
//!
//! Levels that do not say what they bring:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! pub enum FolderLevel { Owner, Write, Read }
//! // error: levels say what each brings: #[levels(chain)] (each brings the ones after it) or #[levels(implies(Admin => [Write], ..))]
//! ```
//!
//! A level that keeps other values:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, PartialEq, Eq, Levels)]
//! #[levels(chain)]
//! pub enum FolderLevel { Owner, Read, #[choice(other)] Other(String) }
//! // error: a level is one of the enum's: `#[choice(other)]` has no place among levels
//! ```
//!
//! The baseline of a table of grants: a key to its target, a user's and a
//! group's keys, a column of its levels.
//!
//! ```
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! # #[levels(chain)]
//! # pub enum FolderLevel { Owner, Write, Read }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder")]
//! pub struct Folder { pub id: FolderId }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder_grant", grants(target = Folder, levels = FolderLevel))]
//! pub struct FolderGrant {
//!     pub id: FolderGrantId,
//!     #[fk(Folder)] pub target_id: FolderId,
//!     pub user_id: Option<i64>,
//!     pub group_id: Option<i64>,
//!     #[column(max_length = 10)] pub permission: FolderLevel,
//! }
//! ```
//!
//! No column of its levels:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! # #[levels(chain)]
//! # pub enum FolderLevel { Owner, Write, Read }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_folder")]
//! # pub struct Folder { pub id: FolderId }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder_grant", grants(target = Folder, levels = FolderLevel))]
//! pub struct FolderGrant {
//!     pub id: FolderGrantId,
//!     #[fk(Folder)] pub target_id: FolderId,
//!     pub user_id: Option<i64>,
//!     #[column(max_length = 10)] pub permission: String,
//! }
//! // error: a grants table has a column of its levels, `FolderLevel`
//! ```
//!
//! No key to its target:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! # #[levels(chain)]
//! # pub enum FolderLevel { Owner, Write, Read }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_folder")]
//! # pub struct Folder { pub id: FolderId }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder_grant", grants(target = Folder, levels = FolderLevel))]
//! pub struct FolderGrant {
//!     pub id: FolderGrantId,
//!     pub target_id: i64,
//!     pub user_id: Option<i64>,
//!     #[column(max_length = 10)] pub permission: FolderLevel,
//! }
//! // error: a grants table has a key to `Folder`: #[fk(Folder)] on its column
//! ```
//!
//! Nobody to hold a grant:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! # #[levels(chain)]
//! # pub enum FolderLevel { Owner, Write, Read }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_folder")]
//! # pub struct Folder { pub id: FolderId }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder_grant", grants(target = Folder, levels = FolderLevel))]
//! pub struct FolderGrant {
//!     pub id: FolderGrantId,
//!     #[fk(Folder)] pub target_id: FolderId,
//!     pub owner: i64,
//!     #[column(max_length = 10)] pub permission: FolderLevel,
//! }
//! // error: a grants table says who holds a grant: a `user_id` or a `group_id` column (or `user = …`, `group = …`)
//! ```
