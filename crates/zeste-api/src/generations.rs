//! The generations of tables: a counter per table raised by every write
//! committed to it, which a cache of something read from the tables
//! compares to know it is stale. The cache plugin keeps them in its store
//! (shared by the processes when it is Redis), and gives them as the
//! service [`TableGenerations`]; zeste-auth's identities read them.

use std::sync::Arc;

use crate::auth::BoxFuture;

/// Where the generations of tables are read.
pub trait Generations: Send + Sync + 'static {
    /// The generation of each table of `database`, in order, as text
    /// (`"0"` for a table never written to since the store started).
    fn read<'a>(&'a self, database: &'a str, tables: &'a [String]) -> BoxFuture<'a, Vec<String>>;
}

/// The service of the generations the application keeps (the cache
/// plugin's), for a plugin that keeps what it read.
#[derive(Clone)]
pub struct TableGenerations(pub Arc<dyn Generations>);
