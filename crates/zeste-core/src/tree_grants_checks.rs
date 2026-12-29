//! The compile errors of grants that walk a tree (`grants(.., down(..))`),
//! as doctests: a baseline that compiles, then each mistake. Hidden from
//! the documentation; `tests/errors.rs` holds each to its `// error:`
//! comment.
//!
//! The baseline: folders, a tree, their grants walking it, a restricted
//! folder letting an owner's grants through.
//!
//! ```
//! # use zeste::prelude::*;
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! #[levels(chain)]
//! pub enum FolderLevel { Owner, Write, Read }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder", tree = "parent_id")]
//! pub struct Folder {
//!     pub id: FolderId,
//!     #[fk(Folder)] pub parent_id: Option<FolderId>,
//!     pub restricted: bool,
//! }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder_grant",
//!         grants(target = Folder, levels = FolderLevel, down(cut = restricted, keeps = [Owner])))]
//! pub struct FolderGrant {
//!     pub id: FolderGrantId,
//!     #[fk(Folder)] pub target_id: FolderId,
//!     pub user_id: Option<i64>,
//!     #[column(max_length = 10)] pub permission: FolderLevel,
//! }
//! ```
//!
//! A target that is not a tree:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! # #[levels(chain)]
//! # pub enum FolderLevel { Owner, Write, Read }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder")]
//! pub struct Folder { pub id: FolderId }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder_grant", grants(target = Folder, levels = FolderLevel, down))]
//! pub struct FolderGrant {
//!     pub id: FolderGrantId,
//!     #[fk(Folder)] pub target_id: FolderId,
//!     pub user_id: Option<i64>,
//!     #[column(max_length = 10)] pub permission: FolderLevel,
//! }
//! // error: `down(..)` walks the target's tree: `Folder` is not one, #[model(tree = "parent_id")]
//! ```
//!
//! A cut that is not a `bool` column:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! # #[levels(chain)]
//! # pub enum FolderLevel { Owner, Write, Read }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder", tree = "parent_id")]
//! pub struct Folder {
//!     pub id: FolderId,
//!     #[fk(Folder)] pub parent_id: Option<FolderId>,
//!     pub restricted: Option<bool>,
//! }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder_grant", grants(target = Folder, levels = FolderLevel, down(cut = restricted)))]
//! pub struct FolderGrant {
//!     pub id: FolderGrantId,
//!     #[fk(Folder)] pub target_id: FolderId,
//!     pub user_id: Option<i64>,
//!     #[column(max_length = 10)] pub permission: FolderLevel,
//! }
//! // error: the cut of `down(..)` is a column of the target of type `bool`
//! ```
//!
//! Levels that pass no cut:
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, Levels)]
//! # #[levels(chain)]
//! # pub enum FolderLevel { Owner, Write, Read }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "t_folder", tree = "parent_id")]
//! # pub struct Folder { pub id: FolderId, #[fk(Folder)] pub parent_id: Option<FolderId> }
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "t_folder_grant", grants(target = Folder, levels = FolderLevel, down(keeps = [Owner])))]
//! pub struct FolderGrant {
//!     pub id: FolderGrantId,
//!     #[fk(Folder)] pub target_id: FolderId,
//!     pub user_id: Option<i64>,
//!     #[column(max_length = 10)] pub permission: FolderLevel,
//! }
//! // error: `keeps` says what passes the cuts: name them, `cut = column`
//! ```
