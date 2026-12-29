//! A geography against another (GeoDjango's `intersects`, `within`,
//! `contains`): the other is a column (through relations), a shape given
//! as a value (a client's polygon), or a box ([`BBox`], a map's view).
//! Each is written with PostGIS's functions of a `geography`, which a
//! GiST index on the column serves (zeste makes one by default).

use crate::expr::{Cond, Expr};
use crate::path::{Nullity, Path, Typed};
use crate::value::{ToValue, Value};

use super::Geographic;

/// What a column's geography is compared with: another column
/// (`Region::shape()`), an expression of one (`Region::shape().centroid()`),
/// a shape of `zeste::db::geo` (a `Polygon`, a `Geometry`, a `Point`), or a
/// [`BBox`].
pub trait GeoOperand {
    /// The geography, as SQL.
    fn geo_operand(self) -> Expr;
}

impl<U: Geographic, M> GeoOperand for Path<U, M> {
    fn geo_operand(self) -> Expr {
        self.into_expr()
    }
}

impl<U: Geographic, M> GeoOperand for Typed<U, M> {
    fn geo_operand(self) -> Expr {
        self.into_expr()
    }
}

/// A shape given as a value: sent as EWKB (its SRID 4326), read as a
/// geography.
impl<T: Geographic + ToValue> GeoOperand for T {
    fn geo_operand(self) -> Expr {
        Expr::Wrapped(
            "CAST(ST_GeomFromEWKB({}) AS geography)",
            Box::new(Expr::Lit(self.to_value())),
        )
    }
}

/// A box of longitudes and latitudes (a map's view: `?in_bbox=` of
/// django-rest-framework-gis): from its south-west corner to its
/// north-east one, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    /// The west edge's longitude.
    pub min_lng: f64,
    /// The south edge's latitude.
    pub min_lat: f64,
    /// The east edge's longitude.
    pub max_lng: f64,
    /// The north edge's latitude.
    pub max_lat: f64,
}

impl BBox {
    /// The box from `(min_lng, min_lat)` to `(max_lng, max_lat)`.
    pub fn new(min_lng: f64, min_lat: f64, max_lng: f64, max_lat: f64) -> BBox {
        BBox {
            min_lng,
            min_lat,
            max_lng,
            max_lat,
        }
    }

    /// `"min_lng,min_lat,max_lng,max_lat"`, as a query string sends it;
    /// `None` for anything else: four numbers, in range, the minimums
    /// below the maximums.
    pub fn parse(text: &str) -> Option<BBox> {
        let numbers: Vec<f64> = text
            .split(',')
            .map(|n| n.trim().parse().ok())
            .collect::<Option<_>>()?;
        let [min_lng, min_lat, max_lng, max_lat] = numbers.as_slice() else {
            return None;
        };
        let lng = |x: &f64| (-180.0..=180.0).contains(x);
        let lat = |y: &f64| (-90.0..=90.0).contains(y);
        let in_range = lng(min_lng) && lng(max_lng) && lat(min_lat) && lat(max_lat);
        (in_range && min_lng < max_lng && min_lat < max_lat)
            .then(|| BBox::new(*min_lng, *min_lat, *max_lng, *max_lat))
    }
}

impl GeoOperand for BBox {
    fn geo_operand(self) -> Expr {
        let corner = |v: f64| Expr::Lit(Value::Float(v));
        Expr::Wrapped(
            "CAST({} AS geography)",
            Box::new(Expr::Func(
                "ST_MakeEnvelope",
                vec![
                    corner(self.min_lng),
                    corner(self.min_lat),
                    corner(self.max_lng),
                    corner(self.max_lat),
                    Expr::Raw("4326"),
                ],
            )),
        )
    }
}

impl<T: Geographic, N: Nullity> Path<T, N> {
    /// It shares a point with `other` (GeoDjango's `intersects`):
    /// `ST_Intersects`. A row without a geography does not match.
    pub fn intersects(self, other: impl GeoOperand) -> Cond {
        relate("ST_Intersects", self.into_expr(), other.geo_operand())
    }

    /// It lies inside `other`, its boundary included (GeoDjango's
    /// `within`, `coveredby`): `ST_CoveredBy`, a geography's (PostGIS's
    /// `ST_Within` is a geometry's).
    pub fn within(self, other: impl GeoOperand) -> Cond {
        relate("ST_CoveredBy", self.into_expr(), other.geo_operand())
    }

    /// It holds `other`, its boundary included (GeoDjango's `contains`,
    /// `covers`): `ST_Covers`, a geography's.
    pub fn contains(self, other: impl GeoOperand) -> Cond {
        relate("ST_Covers", self.into_expr(), other.geo_operand())
    }
}

/// `function(a, b)`, a condition.
fn relate(function: &'static str, a: Expr, b: Expr) -> Cond {
    Cond::Expr(Expr::Func(function, vec![a, b]))
}

#[cfg(test)]
mod tests {
    use super::BBox;

    #[test]
    fn a_box_from_the_query_string() {
        assert_eq!(
            BBox::parse("2.2, 48.8,2.5,48.9"),
            Some(BBox::new(2.2, 48.8, 2.5, 48.9))
        );
        assert_eq!(BBox::parse("2.5,48.8,2.2,48.9"), None);
        assert_eq!(BBox::parse("2.2,48.8,2.5"), None);
        assert_eq!(BBox::parse("2.2,48.8,200,48.9"), None);
        assert_eq!(BBox::parse("a,b,c,d"), None);
    }
}
