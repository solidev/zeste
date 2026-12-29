//! How a column's rows are converted when its type changes: the `USING`
//! of `ALTER COLUMN … TYPE`.
//!
//! A cast does it for most types (`varchar(50)` to `varchar(200)`, `integer`
//! to `bigint`). PostGIS's spatial types need more: a `Polygon` cast to a
//! `MultiPolygon` is refused as soon as a row holds a polygon, so it is
//! made one with `ST_Multi`; a change of SRID is a `ST_Transform`. What no
//! function converts for sure (a `MultiPolygon` to a `Polygon`, a `Point` to
//! a `Polygon`) is written as a cast, marked to be completed: the runner
//! refuses the migration until someone has read it.

/// The expression after `USING`, and why it may fail on the rows that
/// exist, if it may.
#[derive(Debug, PartialEq, Eq)]
pub struct Using {
    pub expression: String,
    pub doubt: Option<String>,
}

/// The conversion of the column `column` (quoted) from the type `from` to
/// the type `to`, both as the models write them.
pub fn using(from: &str, to: &str, column: &str) -> Using {
    let cast = format!("{column}::{to}");
    let doubtful = |why: String| Using {
        expression: cast.clone(),
        doubt: Some(why),
    };
    let (f, t) = match (Spatial::parse(from), Spatial::parse(to)) {
        (None, None) => {
            return Using {
                expression: cast,
                doubt: None,
            };
        }
        (Some(f), Some(t)) => (f, t),
        _ => {
            return doubtful(format!(
                "a {from} column becomes {to}: its rows may not convert."
            ));
        }
    };
    // The functions work on geometries: a geography is cast first.
    let mut expression = match f.base {
        Base::Geography => format!("{column}::geometry"),
        Base::Geometry => column.to_owned(),
    };
    let mut converted = false;
    match (&f.shape, &t.shape) {
        // Any shape fits a column that says none.
        (_, None) => {}
        (Some(a), Some(b)) if a == b => {}
        (Some(a), Some(b)) if !a.multi && b.multi && a.kind == b.kind && a.dims == b.dims => {
            expression = format!("ST_Multi({expression})");
            converted = true;
        }
        (None, Some(_)) => {
            return doubtful(format!("the rows of a {from} column may not all be {to}."));
        }
        (Some(_), Some(_)) => {
            return doubtful(format!("the rows of a {from} column are not {to}."));
        }
    }
    let (from_srid, to_srid) = (f.srid(), t.srid());
    if let Some(to_srid) = to_srid
        && from_srid != Some(to_srid)
    {
        expression = match from_srid {
            // Rows without a system: they are said to be in the new one.
            None | Some(0) => format!("ST_SetSRID({expression}, {to_srid})"),
            Some(_) => format!("ST_Transform({expression}, {to_srid})"),
        };
        converted = true;
    }
    Using {
        expression: if converted {
            format!("{expression}::{to}")
        } else {
            // Only the base or the constraint changes: PostGIS's cast.
            cast
        },
        doubt: None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Base {
    Geography,
    Geometry,
}

/// `Polygon`, `MultiPointZ`: the kind, lowercase, without `multi` and the
/// dimensions.
#[derive(Debug, PartialEq, Eq)]
struct Shape {
    multi: bool,
    kind: String,
    /// `""`, `"z"`, `"m"` or `"zm"`.
    dims: String,
}

/// A spatial type: `geography(Polygon,4326)`, `geometry`, `geometry(Point)`.
#[derive(Debug, PartialEq, Eq)]
struct Spatial {
    base: Base,
    /// `None` for any shape (`geometry`, `geometry(Geometry, 2154)`).
    shape: Option<Shape>,
    /// As written; see [`Spatial::srid`].
    srid: Option<i32>,
}

impl Spatial {
    fn parse(sql_type: &str) -> Option<Spatial> {
        let text: String = sql_type
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_lowercase();
        let text = text.strip_prefix("public.").unwrap_or(&text);
        let (base, rest) = match text.split_once('(') {
            Some((base, rest)) => (base, Some(rest.strip_suffix(')')?)),
            None => (text, None),
        };
        let base = match base {
            "geography" => Base::Geography,
            "geometry" => Base::Geometry,
            _ => return None,
        };
        let mut parts = rest.into_iter().flat_map(|r| r.split(','));
        let shape = parts.next().and_then(Shape::parse);
        let srid = match parts.next() {
            Some(srid) => Some(srid.parse().ok()?),
            None => None,
        };
        Some(Spatial { base, shape, srid })
    }

    /// The SRID the rows are in: a geography's is 4326 unless it says
    /// otherwise; a geometry without one has none (`None`).
    fn srid(&self) -> Option<i32> {
        match (self.base, self.srid) {
            (_, Some(srid)) => Some(srid),
            (Base::Geography, None) => Some(4326),
            (Base::Geometry, None) => None,
        }
    }
}

impl Shape {
    fn parse(text: &str) -> Option<Shape> {
        let (text, dims) = if let Some(rest) = text.strip_suffix("zm") {
            (rest, "zm")
        } else if let Some(rest) = text.strip_suffix('z') {
            (rest, "z")
        } else if let Some(rest) = text.strip_suffix('m') {
            (rest, "m")
        } else {
            (text, "")
        };
        if text == "geometry" {
            return None;
        }
        let (multi, kind) = match text.strip_prefix("multi") {
            Some(kind) => (true, kind),
            None => (false, text),
        };
        Some(Shape {
            multi,
            kind: kind.to_owned(),
            dims: dims.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sure(from: &str, to: &str) -> String {
        let using = using(from, to, "\"shape\"");
        assert_eq!(using.doubt, None, "{from} to {to}");
        using.expression
    }

    fn doubtful(from: &str, to: &str) -> String {
        let using = using(from, to, "\"shape\"");
        assert_eq!(using.expression, format!("\"shape\"::{to}"));
        using.doubt.expect("a doubt")
    }

    #[test]
    fn a_type_that_is_not_spatial_is_cast() {
        assert_eq!(sure("character varying(50)", "text"), r#""shape"::text"#);
    }

    #[test]
    fn a_single_shape_becomes_its_multi_shape() {
        assert_eq!(
            sure("geography(Polygon,4326)", "geography(MultiPolygon,4326)"),
            r#"ST_Multi("shape"::geometry)::geography(MultiPolygon,4326)"#
        );
        assert_eq!(
            sure("geometry(Point, 2154)", "geometry(MultiPoint, 2154)"),
            r#"ST_Multi("shape")::geometry(MultiPoint, 2154)"#
        );
        // The geography's SRID is 4326 when it does not say it.
        assert_eq!(
            sure("geography(LINESTRINGZ)", "geography(MultiLineStringZ,4326)"),
            r#"ST_Multi("shape"::geometry)::geography(MultiLineStringZ,4326)"#
        );
    }

    #[test]
    fn another_srid_is_a_transform() {
        assert_eq!(
            sure("geometry(Polygon,2154)", "geometry(Polygon,4326)"),
            r#"ST_Transform("shape", 4326)::geometry(Polygon,4326)"#
        );
        assert_eq!(
            sure("geometry(Polygon,2154)", "geography(MultiPolygon,4326)"),
            r#"ST_Transform(ST_Multi("shape"), 4326)::geography(MultiPolygon,4326)"#
        );
        // Rows without a system are given one.
        assert_eq!(
            sure("geometry(Point)", "geometry(Point,4326)"),
            r#"ST_SetSRID("shape", 4326)::geometry(Point,4326)"#
        );
    }

    #[test]
    fn the_base_or_a_wider_shape_is_postgis_cast() {
        assert_eq!(
            sure("geography(Point,4326)", "geometry(Point,4326)"),
            r#""shape"::geometry(Point,4326)"#
        );
        assert_eq!(
            sure("geometry(Polygon,4326)", "geometry"),
            r#""shape"::geometry"#
        );
        assert_eq!(
            sure("geography(Polygon,4326)", "geography(Geometry,4326)"),
            r#""shape"::geography(Geometry,4326)"#
        );
    }

    #[test]
    fn what_may_not_convert_is_doubted() {
        doubtful("geography(MultiPolygon,4326)", "geography(Polygon,4326)");
        doubtful("geometry(Point,4326)", "geometry(Polygon,4326)");
        doubtful("geometry(Point,4326)", "geometry(PointZ,4326)");
        doubtful("geometry", "geometry(Polygon,4326)");
        doubtful("text", "geometry(Point,4326)");
        doubtful("geography(Point,4326)", "text");
    }
}
