//! The compile errors of pgvector's indexes (`#[index(hnsw(..))]`,
//! `#[index(ivfflat(..))]`, zeste's feature `vector`), as doctests: a
//! baseline that compiles, then each mistake, which must not. Hidden from
//! the documentation; `tests/errors.rs` holds each to its `// error:`
//! comment, built with the features its `// features:` comment names.
//!
//! The baseline: an HNSW index for the cosine distance, an IVFFlat one on
//! a `halfvec`, a partial one on a column without a dimension, and a
//! search ordered by a distance. Built with the feature.

/// ```
/// # use zeste::prelude::*;
/// # use zeste::db::types::{HalfVec, Vector};
/// # // features: vector
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_chunk")]
/// #[index(hnsw(embedding, cosine), m = 16, ef_construction = 64)]
/// #[index(ivfflat(half, l2), lists = 100)]
/// #[index(hnsw(free, cosine), dimensions = 1024, where = "model = 'bge-m3'", name = "t_chunk_bge_m3")]
/// pub struct Chunk {
///     pub id: i64,
///     #[column(sql = "vector(3)")]
///     pub embedding: Option<Vector>,
///     #[column(sql = "halfvec(3)")]
///     pub half: Option<HalfVec>,
///     #[column(sql = "vector")]
///     pub free: Option<Vector>,
///     pub model: String,
/// }
/// let q = Vector(vec![1.0, 0.0, 0.0]);
/// let _ = Query::<Chunk>::new()
///     .order_by([Chunk::embedding().cosine_distance(&q).asc()])
///     .limit(10);
/// ```
pub mod baseline {}

/// A vector index on a column that is not a vector.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # // features: vector
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_chunk")]
/// #[index(hnsw(label, cosine))]
/// pub struct Chunk { pub id: i64, pub label: String }
/// // error: a vector index is on a column of pgvector (`Vector`, `HalfVec`), with zeste's feature `vector`; `std::string::String` is not one
/// ```
pub mod not_a_vector {}

/// An IVFFlat index for the `l1` distance, which pgvector does not build.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::db::types::Vector;
/// # // features: vector
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_chunk")]
/// #[index(ivfflat(embedding, l1), lists = 100)]
/// pub struct Chunk { pub id: i64, #[column(sql = "vector(3)")] pub embedding: Vector }
/// // error: an IVFFlat index does not serve `l1`: pgvector builds it for `l2`, `cosine` and `inner_product`; an HNSW index serves `l1`
/// ```
pub mod ivfflat_l1 {}

/// A parameter of the other method: `lists` is IVFFlat's.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::db::types::Vector;
/// # // features: vector
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_chunk")]
/// #[index(hnsw(embedding, cosine), lists = 100)]
/// pub struct Chunk { pub id: i64, #[column(sql = "vector(3)")] pub embedding: Vector }
/// // error: an HNSW index takes `m` and `ef_construction`
/// ```
pub mod hnsw_lists {}

/// A distance pgvector does not have.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::db::types::Vector;
/// # // features: vector
/// #[derive(Debug, Clone, Model)]
/// #[model(table = "t_chunk")]
/// #[index(hnsw(embedding, dot))]
/// pub struct Chunk { pub id: i64, #[column(sql = "vector(3)")] pub embedding: Vector }
/// // error: a vector index's distance is `l2`, `cosine`, `inner_product` or `l1`
/// ```
pub mod unknown_distance {}

/// `similar` on a resource that shows every row: said `public`, or
/// refused.
///
/// ```compile_fail
/// # use zeste::prelude::*;
/// # use zeste::db::types::Vector;
/// # // features: vector
/// # #[derive(Debug, Clone, Model)]
/// # #[model(table = "t_chunk")]
/// # pub struct Chunk { pub id: i64, #[column(sql = "vector(3)")] pub embedding: Vector }
/// # #[zeste::serializer(model = Chunk, fields(id))]
/// # pub struct ChunkOut {}
/// #[derive(zeste::Resource)]
/// #[resource(model = Chunk, path = "chunks", out = ChunkOut, similar(embedding, cosine))]
/// #[rule(anyone)]
/// pub struct ChunkResource;
/// // error: `similar` answers the rows the list shows this user, and this resource shows every row to whoever may list it: restrict them (`mode`, `query`), or say `similar(.., public)`
/// ```
pub mod similar_unrestricted {}
