//! Geographic columns: distances, and what a shape measures.
//!
//! The types themselves belong to the database layer, which knows how the
//! engine stores them; they mark themselves with [`Geographic`] (any
//! geography) and [`GeoPoint`] (a point), and their paths get the
//! operations below; a geography against another (`intersects`,
//! `within`, `contains`) is `shapes.rs`. Coordinates are WGS 84 (SRID 4326), distances in
//! metres, areas in square metres, on a `geography`.

mod shapes;

pub use shapes::{BBox, GeoOperand};

use crate::expr::{Cond, Expr};
use crate::path::{Path, Typed};
use crate::value::Value;

/// A column type that holds a geography: a point, a polygon, any shape.
pub trait Geographic {}

/// A column type that holds a geographic point.
pub trait GeoPoint: Geographic {}

/// A point as the engine reads it: `ST_GeogFromText('SRID=4326;POINT(lng lat)')`.
fn geography(lng: f64, lat: f64) -> Expr {
    let text = format!("SRID=4326;POINT({lng} {lat})");
    Expr::Func("ST_GeogFromText", vec![Expr::Lit(Value::Text(text))])
}

impl<T: Geographic, N: crate::path::Nullity> Path<T, N> {
    /// The point is at most `meters` away from `(lng, lat)`. A row without a
    /// point does not match.
    pub fn within_meters(self, lng: f64, lat: f64, meters: f64) -> Cond {
        Cond::Expr(Expr::Func(
            "ST_DWithin",
            vec![
                self.into_expr(),
                geography(lng, lat),
                Expr::Lit(Value::Float(meters)),
            ],
        ))
    }

    /// The distance in metres from the point to `(lng, lat)`; NULL without a
    /// point.
    pub fn distance_to(self, lng: f64, lat: f64) -> Typed<f64, N> {
        Typed::new(Expr::Func(
            "ST_Distance",
            vec![self.into_expr(), geography(lng, lat)],
        ))
    }

    /// Its distance in metres to the geography of another column (through
    /// relations: a producer's location and a storage's); NULL when either
    /// is.
    pub fn distance<U: Geographic, M: crate::path::Nullity>(
        self,
        other: Path<U, M>,
    ) -> Typed<f64, N::Join<M>> {
        Typed::new(Expr::Func(
            "ST_Distance",
            vec![self.into_expr(), other.into_expr()],
        ))
    }

    /// It is at most `meters` away from another column's geography.
    pub fn within_meters_of<U: Geographic, M>(self, other: Path<U, M>, meters: f64) -> Cond {
        Cond::Expr(Expr::Func(
            "ST_DWithin",
            vec![
                self.into_expr(),
                other.into_expr(),
                Expr::Lit(Value::Float(meters)),
            ],
        ))
    }

    /// Its centroid, as a point column holds one: what GEOS's `centroid` is
    /// (Django's `poly.centroid`), computed on the coordinates.
    /// `Update::set(GeoCommune::position(), GeoCommune::shape().centroid())`.
    pub fn centroid<P: GeoPoint>(self) -> Typed<P, N> {
        Typed::new(Expr::Wrapped(
            "CAST(ST_Centroid(CAST({} AS geometry)) AS geography)",
            Box::new(self.into_expr()),
        ))
    }

    /// Its area in square metres (0 for a point or a line).
    pub fn area(self) -> Typed<f64, N> {
        Typed::new(Expr::Func("ST_Area", vec![self.into_expr()]))
    }

    /// It covers the point `(lng, lat)`: a zone that holds a place.
    pub fn covers(self, lng: f64, lat: f64) -> Cond {
        Cond::Expr(Expr::Func(
            "ST_Covers",
            vec![self.into_expr(), geography(lng, lat)],
        ))
    }
}

impl<T: GeoPoint, N> Path<T, N> {
    /// The point is `(lng, lat)`, exactly (Django's `position=point`). A row
    /// without a point does not match.
    pub fn is_point(self, lng: f64, lat: f64) -> Cond {
        Cond::Expr(Expr::Func(
            "ST_Equals",
            vec![
                Expr::Wrapped("CAST({} AS geometry)", Box::new(self.into_expr())),
                Expr::Wrapped("CAST({} AS geometry)", Box::new(geography(lng, lat))),
            ],
        ))
    }
}
