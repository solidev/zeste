//! A query read in chunks (`Db::chunks`, zeste-db's): each chunk one
//! statement, `… AND key > $last ORDER BY key LIMIT size`, its key read
//! last to start the next one. Django's `.iterator(chunk_size=…)`, by a
//! keyset on the key rather than a server-side cursor: nothing is held
//! between two chunks.
//!
//! [`ChunkRow`] says what a chunk's rows are: the models for a query of
//! the model's columns, its tuples or its `Row`s for a query that
//! selected them.

use super::{Query, Select};
use crate::error::Error;
use crate::expr::{Cond, Expr, Op, PathRef};
use crate::meta::Model;
use crate::path::{SelectItem, Untyped};
use crate::value::Value;

/// The name the key is read under, after the query's own columns.
const KEY: &str = "__zeste_chunk_key";

/// What a chunk's rows are read as, for a query of `M` whose output is
/// `Self`: the model itself for its own columns (`Untyped`), the tuple or
/// the `Row` a `select` chose.
pub trait ChunkRow<M> {
    /// One row of a chunk.
    type Row;
}

impl<M: Model> ChunkRow<M> for Untyped {
    type Row = M;
}

macro_rules! tuple_chunk_row {
    ($($name:ident),+) => {
        impl<M, $($name),+> ChunkRow<M> for ($($name,)+) {
            type Row = ($($name,)+);
        }
    };
}

tuple_chunk_row!(A);
tuple_chunk_row!(A, B);
tuple_chunk_row!(A, B, C);
tuple_chunk_row!(A, B, C, D);
tuple_chunk_row!(A, B, C, D, E);
tuple_chunk_row!(A, B, C, D, E, F);
tuple_chunk_row!(A, B, C, D, E, F, G);
tuple_chunk_row!(A, B, C, D, E, F, G, H);
tuple_chunk_row!(A, B, C, D, E, F, G, H, I);
tuple_chunk_row!(A, B, C, D, E, F, G, H, I, J);
tuple_chunk_row!(A, B, C, D, E, F, G, H, I, J, K);
tuple_chunk_row!(A, B, C, D, E, F, G, H, I, J, K, L);

impl<M: Model, Out> Query<M, Out> {
    /// The query's `limit`: how many rows a walk in chunks reads in all.
    #[doc(hidden)]
    pub fn chunks_total(&self) -> Option<u64> {
        self.select.limit
    }

    /// The chunk of at most `size` rows after the key `after` (the first
    /// one without it): the query's conditions, `key > after`, ordered by
    /// the key, the key read last. Its own order is replaced; an offset
    /// or a grouping is refused (a keyset skips rows by their key, not by
    /// their position, and reads rows, not groups).
    #[doc(hidden)]
    pub fn chunk(&self, after: Option<Value>, size: u64) -> Result<Select, Error> {
        let mut select = self.select.clone();
        if select.offset.is_some() {
            return Err(Error::Unsupported(format!(
                "a query on {} with an offset is read in chunks: an offset skips rows by their \
                 position, the chunks by their key; filter instead (`key > …`)",
                M::TABLE
            )));
        }
        if !select.group_by.is_empty() {
            return Err(Error::Unsupported(format!(
                "a grouped query on {} is read in chunks: the chunks follow the rows' key, a \
                 grouped query gives groups; read it whole (`db.rows`)",
                M::TABLE
            )));
        }
        let key = Expr::Col(PathRef {
            root: M::TABLE,
            hops: Vec::new(),
            col: M::PK,
        });
        if let Some(after) = after {
            select
                .filters
                .push(Cond::Cmp(key.clone(), Op::Gt, Expr::Lit(after)));
        }
        select.order = vec![Self::by_key()];
        select.limit = Some(size);
        match select.columns.is_empty() {
            true => select.extras.push((KEY.to_owned(), Some(key))),
            false => select.columns.push(SelectItem {
                expr: key,
                alias: Some(KEY.to_owned()),
            }),
        }
        Ok(select)
    }
}

#[cfg(test)]
mod tests;
