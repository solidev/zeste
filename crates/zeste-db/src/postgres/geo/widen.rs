//! A geography read as any [`Geometry`]: a polygon or a multipolygon
//! column, or an expression of one, selected into a `Geometry` field. The
//! same SQL: only the Rust type changes (zeste-query does not know the
//! geometry types, so the method is written here).

use zeste_query::geo::Geographic;
use zeste_query::{Nullity, Path, Typed};

use super::Geometry;

/// `as_geometry()` on a path or an expression of a geographic type
/// (`Point`, `Polygon`, `MultiPolygon`, `Shape`): in the prelude.
pub trait GeometryExt {
    /// Its nullity, kept.
    type Null: Nullity;

    /// The value read as any geometry: `#[row(expr =
    /// Zone::geom().as_geometry())] geom: Option<Geometry>`. (`as_`
    /// although it takes the path by value: a path is a small value
    /// consumed by every method, as `as_text()` is.)
    #[allow(clippy::wrong_self_convention)]
    fn as_geometry(self) -> Typed<Geometry, Self::Null>;
}

impl<T: Geographic, N: Nullity> GeometryExt for Path<T, N> {
    type Null = N;

    fn as_geometry(self) -> Typed<Geometry, N> {
        Typed::new(self.into_expr())
    }
}

impl<T: Geographic, N: Nullity> GeometryExt for Typed<T, N> {
    type Null = N;

    fn as_geometry(self) -> Typed<Geometry, N> {
        Typed::new(self.into_expr())
    }
}
