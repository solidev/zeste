//! pgvector's distances, as typed expressions: what pgvector-python's
//! `CosineDistance`, `L2Distance`, `MaxInnerProduct` and `L1Distance` are
//! in Django. Each is written as pgvector's operator (`<=>`, `<->`, `<#>`,
//! `<+>`), not a function, so that an HNSW or IVFFlat index serves an
//! `order_by` on it with a `limit`.
//!
//! The column types belong to the database layer (`Vector`, `HalfVec`),
//! which marks them with [`VectorType`]. The methods are behind zeste's
//! feature `vector`: without it a call is refused when the code compiles,
//! with a sentence; with it `zeste check` wants a domain declaring the
//! extension `vector`.
//!
//! A distance is only an expression: the rows it orders are those of the
//! query it is put in. A search a user runs starts from the rows that
//! user may see (a resource's mode, `M::granted(user, level)`).

use crate::expr::Expr;
use crate::path::{Nullity, Operand, Path, Typed};

mod dimensions;
mod scan;
pub use dimensions::with_dimensions;
pub use scan::{Hnsw, Iterative, IvfFlat, ScanSettings, VectorScan};

/// A column type of pgvector: `vector` or `halfvec`.
pub trait VectorType {
    /// The type's name in SQL, without a dimension: `"vector"`,
    /// `"halfvec"`.
    const SQL_NAME: &'static str;
    /// Its indexes' operator classes, one per distance, in the order of
    /// [`Distance`]: `vector_l2_ops`, `vector_cosine_ops`,
    /// `vector_ip_ops`, `vector_l1_ops`.
    const OPS: [&'static str; 4];

    /// Its values, to compute a distance in Rust.
    fn values(&self) -> &[f32];

    /// A vector of these values: a searched text's.
    fn from_values(values: Vec<f32>) -> Self;
}

/// A distance an index is built for, its operator class's place in
/// [`VectorType::OPS`]; what a resource's `similar(..)` orders by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distance {
    /// `<->`, `l2_distance`.
    L2 = 0,
    /// `<=>`, `cosine_distance`.
    Cosine = 1,
    /// `<#>`, `max_inner_product`.
    InnerProduct = 2,
    /// `<+>`, `l1_distance` (HNSW only).
    L1 = 3,
}

impl Distance {
    /// The distance between two vectors, as pgvector computes it (the
    /// inner product negated, as `<#>` gives it).
    pub fn between(self, a: &[f32], b: &[f32]) -> f64 {
        let pairs = || a.iter().zip(b).map(|(x, y)| (f64::from(*x), f64::from(*y)));
        match self {
            Distance::L2 => pairs().map(|(x, y)| (x - y) * (x - y)).sum::<f64>().sqrt(),
            Distance::L1 => pairs().map(|(x, y)| (x - y).abs()).sum(),
            Distance::InnerProduct => -pairs().map(|(x, y)| x * y).sum::<f64>(),
            Distance::Cosine => {
                let dot: f64 = pairs().map(|(x, y)| x * y).sum();
                let norm = |v: &[f32]| v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
                1.0 - dot / (norm(a) * norm(b))
            }
        }
    }

    /// `column <op> other`, the distance as an expression.
    pub fn expr<V: VectorType, N: Nullity + VectorFeature, O: Operand<V>>(
        self,
        column: Path<V, N>,
        other: O,
    ) -> Typed<f64, N::Join<O::Null>> {
        match self {
            Distance::L2 => column.l2_distance(other),
            Distance::Cosine => column.cosine_distance(other),
            Distance::InnerProduct => column.max_inner_product(other),
            Distance::L1 => column.l1_distance(other),
        }
    }
}

/// A column an HNSW or IVFFlat index is built on: a `Vector` or a
/// `HalfVec` (in an `Option` or not), with zeste's feature `vector`.
#[diagnostic::on_unimplemented(
    message = "a vector index is on a column of pgvector (`Vector`, `HalfVec`), with zeste's feature `vector`; `{Self}` is not one",
    label = "`#[index(hnsw(..))]` and `#[index(ivfflat(..))]` name a vector column",
    note = "an index of another kind is `#[index(on(..))]`, or written by hand: `#[index(name = \"…\", sql = \"…\")]`"
)]
pub trait VectorIndexed {
    /// The operator classes of the column's type.
    const OPS: [&'static str; 4];
    /// The column's type, without a dimension.
    const SQL_NAME: &'static str;
}

#[cfg(feature = "vector")]
impl<V: VectorType> VectorIndexed for V {
    const OPS: [&'static str; 4] = V::OPS;
    const SQL_NAME: &'static str = V::SQL_NAME;
}

/// What the distance methods ask of the vector's nullity: implemented for
/// every nullity with zeste's feature `vector`, for none without it. So a
/// call without the feature is refused, and says which feature to turn on.
#[diagnostic::on_unimplemented(
    message = "vector distances need zeste's feature `vector`: `zeste = {{ version = \"…\", features = [\"vector\"] }}`",
    label = "the distances read PostgreSQL's extension pgvector",
    note = "with the feature, a domain declares the extension: `.extension(\"vector\")`"
)]
pub trait VectorFeature {}

#[cfg(feature = "vector")]
impl<N: Nullity> VectorFeature for N {}

/// `(left <op> right)`: a distance, `double precision`.
fn distance<T, N: Nullity, O: Operand<T>>(
    left: Expr,
    op: &'static str,
    right: O,
) -> Typed<f64, N::Join<O::Null>> {
    Typed::new(Expr::Infix(Box::new(left), op, Box::new(right.into_expr())))
}

/// The distance methods, shared by `Path<V>` and `Typed<V>`.
macro_rules! vector_distances {
    ($ty:ident) => {
        impl<V: VectorType, N: Nullity> $ty<V, N> {
            /// The cosine distance to `other` (`<=>`), 0 for the same
            /// direction to 2 for the opposite: the usual one for text
            /// embeddings. `.asc()` orders the closest first, `.lt(0.3)`
            /// keeps the close ones. Django's `CosineDistance`.
            pub fn cosine_distance<O: Operand<V>>(self, other: O) -> Typed<f64, N::Join<O::Null>>
            where
                N: VectorFeature,
            {
                distance::<V, N, O>(self.into_expr(), "<=>", other)
            }

            /// The Euclidean distance to `other` (`<->`). Django's
            /// `L2Distance`.
            pub fn l2_distance<O: Operand<V>>(self, other: O) -> Typed<f64, N::Join<O::Null>>
            where
                N: VectorFeature,
            {
                distance::<V, N, O>(self.into_expr(), "<->", other)
            }

            /// The inner product with `other`, negated (`<#>`), so that
            /// `.asc()` orders the largest product first: for normalized
            /// vectors, the fastest. Django's `MaxInnerProduct`.
            pub fn max_inner_product<O: Operand<V>>(self, other: O) -> Typed<f64, N::Join<O::Null>>
            where
                N: VectorFeature,
            {
                distance::<V, N, O>(self.into_expr(), "<#>", other)
            }

            /// The taxicab distance to `other` (`<+>`), the sum of the
            /// differences. Django's `L1Distance`. HNSW indexes serve it,
            /// IVFFlat ones do not.
            pub fn l1_distance<O: Operand<V>>(self, other: O) -> Typed<f64, N::Join<O::Null>>
            where
                N: VectorFeature,
            {
                distance::<V, N, O>(self.into_expr(), "<+>", other)
            }
        }
    };
}

/// A column without a dimension, cast to one (`with_dimensions`).
macro_rules! vector_dimensions {
    ($ty:ident) => {
        impl<V: VectorType, N: Nullity> $ty<V, N> {
            /// The vector cast to `n` dimensions, `(column::vector(n))`:
            /// on a column without a dimension, the expression an index
            /// built with `dimensions = n` is on. A search that orders by
            /// a distance on it is served by that index; one on the bare
            /// column is not.
            pub fn with_dimensions(self, n: u16) -> Typed<V, N>
            where
                N: VectorFeature,
            {
                Typed::new(with_dimensions(self.into_expr(), V::SQL_NAME, n))
            }
        }
    };
}

vector_dimensions!(Path);

vector_dimensions!(Typed);

vector_distances!(Path);

vector_distances!(Typed);
