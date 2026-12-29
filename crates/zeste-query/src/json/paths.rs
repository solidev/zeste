//! [`JsonPaths`]: what a value held in a JSON column gives as a node.
//! A scalar gives a [`Typed`] of itself, its text cast to its SQL type;
//! an `Option` its content's node, possibly missing; a struct of the
//! application the node `#[derive(JsonPaths)]` writes.

use super::JsonAt;
use crate::path::{Nullity, Typed};

/// A type held in a JSON column, and its node there: what a key holding
/// it gives (`ProviderMapping::stats().billitems_6m()`, a `Typed<i64>`).
/// `#[zeste::json]` (or `#[derive(zeste::JsonPaths)]`) writes it for a type
/// of the application.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no JSON paths: it cannot be held in a `Json<..>` column",
    label = "no JSON paths",
    note = "put `#[zeste::json]` on it (`#[derive(zeste::JsonPaths)]` when it writes serde's derives itself); a type of another crate goes in a newtype of yours that derives them"
)]
pub trait JsonPaths: Sized {
    /// Whether it says a shape (any JSON does not): what `zeste dbcheck`
    /// reads the rows of a column holding it as.
    const TYPED: bool = true;
    /// Its node, `N` whether it may be missing.
    type At<N: Nullity>;
    /// Its node at `at`.
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> Self::At<N>;
}

/// A type whose default SQL knows: what a `#[serde(default)]` key holding
/// it is read as when it is missing (`COALESCE(…, 0)`).
pub trait JsonDefault {
    /// The default's SQL, as the key's node reads it: a scalar's value
    /// (`0`, `''`), a list's or a map's JSON (`'[]'::jsonb`).
    const SQL_DEFAULT: &'static str;
}

macro_rules! scalars {
    ($($ty:ty $(=> $default:literal)?),* $(,)?) => {$(
        impl JsonPaths for $ty {
            type At<N: Nullity> = Typed<$ty, N>;
            fn node<N: Nullity>(at: JsonAt<Self, N>) -> Typed<$ty, N> {
                at.scalar()
            }
        }
        $(impl JsonDefault for $ty {
            const SQL_DEFAULT: &'static str = $default;
        })?
    )*};
}

scalars!(
    i16 => "0",
    i32 => "0",
    i64 => "0",
    f32 => "0",
    f64 => "0",
    bool => "FALSE",
    String => "''",
    jiff::civil::Date,
    jiff::civil::Time,
    jiff::civil::DateTime,
    jiff::Timestamp,
    uuid::Uuid,
);

#[cfg(feature = "decimal")]
scalars!(rust_decimal::Decimal => "0");

/// A key that may hold nothing: its content's node, possibly missing.
impl<U: JsonPaths> JsonPaths for Option<U> {
    type At<N: Nullity> = U::At<N::OrNull>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> Self::At<N> {
        U::node(at.retyped())
    }
}
