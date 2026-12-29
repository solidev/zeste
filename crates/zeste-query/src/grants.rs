//! Permissions per object: levels that imply one another (`levels.rs`:
//! [`Levels`], what `#[derive(Levels)]` writes, and [`LevelSet`]), and
//! tables of grants, who has which level on which object (`table.rs`:
//! [`Grants`], what `#[model(grants(..))]` writes, and the condition and
//! the reads they give); grants that walk down a tree (`down.rs`: [`Down`],
//! what `down(..)` declares).

mod down;
mod levels;
mod table;
mod user_key;

pub use down::{CutColumn, Down, held_any, navigable};
pub use levels::{LevelSet, Levels};
pub use table::{
    Grantee, Grants, GrantsTable, HasGrants, Inherit, inherited_gives, inherited_giving,
    keys_where, stored,
};
pub use user_key::{GroupKeys, UserKey, UserKeyed};
