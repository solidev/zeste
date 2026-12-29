//! What a port of a Django application answers as Django did (feature
//! `django`), so that a client of the old API reads the new one unchanged.
//!
//! - [`time`]: a moment as Django writes it with `USE_TZ = False`: the local
//!   time of `TIME_ZONE`, without its zone;
//! - [`duration`]: an interval as Django writes it (`1 02:30:00`), where
//!   zeste writes ISO 8601;
//! - [`ewkt`]: a geometry as GeoDjango writes it through a plain DRF
//!   serializer (`SRID=4326;POINT (2.35 48.85)`), and a point read from
//!   WKT as GeoDjango reads one.
//!
//! A deletion tried first, a Django application's `safe_delete`, is zeste's own
//! ([`zeste::api::delete::safe_delete`]): a native application has the same
//! use for it.
//!
//! Found by porting a real Django application's locations.

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

pub mod time {
    //! Django's local times.
    //!
    //! With `USE_TZ = False`, Django writes a `timestamp with time zone` as
    //! the naive local time of `TIME_ZONE`, in ISO format, with microseconds
    //! only when there are some (`2024-03-10T18:37:54.144655`,
    //! `2023-01-09T13:52:00`). zeste writes a `Timestamp` with its zone,
    //! so a serializer field converts it: `#[field(with = local)]`.
    //!
    //! The zone is set once, when the application starts
    //! ([`set_time_zone`]); UTC until then.

    use std::sync::OnceLock;

    use serde::{Serialize, Serializer};
    use zeste::db::jiff::Timestamp;
    use zeste::db::jiff::civil::DateTime;
    use zeste::db::jiff::tz::TimeZone;

    static ZONE: OnceLock<TimeZone> = OnceLock::new();

    /// Django's `TIME_ZONE`, for every [`local`] time:
    /// `jiff::tz::get!("Europe/Paris")` (after `use zeste::db::jiff;`), whose
    /// name is checked when the code compiles. Only the first call counts; answers whether it was that
    /// one.
    pub fn set_time_zone(zone: TimeZone) -> bool {
        ZONE.set(zone).is_ok()
    }

    /// The zone [`set_time_zone`] set, UTC before.
    fn zone() -> &'static TimeZone {
        static UTC: TimeZone = TimeZone::UTC;
        ZONE.get().unwrap_or(&UTC)
    }

    /// A moment, written as Django writes it: local, without its zone.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct LocalDateTime(pub DateTime);

    impl Serialize for LocalDateTime {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            // Python's `isoformat()`: the microseconds only when not zero.
            let format = if self.0.subsec_nanosecond() == 0 {
                "%Y-%m-%dT%H:%M:%S"
            } else {
                "%Y-%m-%dT%H:%M:%S%.6f"
            };
            serializer.collect_str(&self.0.strftime(format))
        }
    }

    /// Read back from an answer (a test's typed call): the local time as
    /// it was written, its microseconds or not.
    impl<'de> serde::Deserialize<'de> for LocalDateTime {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let text = String::deserialize(deserializer)?;
            DateTime::strptime("%Y-%m-%dT%H:%M:%S%.f", &text)
                .map(LocalDateTime)
                .map_err(|_| {
                    serde::de::Error::custom(format!(
                        "`{text}` is not a local time (`2024-03-10T18:37:54`)"
                    ))
                })
        }
    }

    impl zeste::api::openapi::JsonSchema for LocalDateTime {
        /// A local time without its zone: not what `date-time` means.
        fn schema(_: &mut zeste::api::openapi::Components) -> serde_json::Value {
            serde_json::json!({
                "type": "string",
                "description": "A local time, without its zone (Django's USE_TZ = False).",
                "example": "2024-03-10T18:37:54.144655",
            })
        }
    }

    /// For `#[field(with = local)]` on a non-null timestamp column.
    pub fn local(moment: Timestamp) -> LocalDateTime {
        LocalDateTime(zone().to_datetime(moment))
    }

    /// For `#[field(with = local_opt)]` on a nullable one.
    pub fn local_opt(moment: Option<Timestamp>) -> Option<LocalDateTime> {
        moment.map(local)
    }

    /// A moment as a client of Django sends it, in an input: a local time
    /// of `TIME_ZONE` without its zone (what Django answers, so what its
    /// clients send back: `2026-01-02T08:00:00`, `2026-01-02T08:00`), or a
    /// moment with its zone (`…+01:00`, `…Z`). Written as the column's
    /// `Timestamp`.
    ///
    /// A moment with its zone keeps it here. Django with `USE_TZ = False`
    /// does not: DRF makes it the naive time of UTC (`make_naive(value,
    /// utc)`), which the database then reads as local, an hour or two
    /// early in Paris. A difference, on purpose.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct LocalDateTimeIn(pub Timestamp);

    impl LocalDateTimeIn {
        /// The moment of a text as DRF's `DateTimeField` reads it.
        pub fn parse(text: &str) -> Option<LocalDateTimeIn> {
            let text = text.trim();
            if let Some(aware) = zeste::__private::rfc3339(text) {
                return Some(LocalDateTimeIn(aware));
            }
            let naive = [
                "%Y-%m-%dT%H:%M:%S%.f",
                "%Y-%m-%dT%H:%M",
                "%Y-%m-%d %H:%M:%S%.f",
                "%Y-%m-%d %H:%M",
            ]
            .iter()
            .find_map(|format| DateTime::strptime(format, text).ok())?;
            // A time that does not exist (the spring change) is read as the
            // one after it; one that exists twice, the first: what jiff
            // calls compatible.
            zone().to_timestamp(naive).ok().map(LocalDateTimeIn)
        }
    }

    impl<'de> serde::Deserialize<'de> for LocalDateTimeIn {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let text = String::deserialize(deserializer)?;
            LocalDateTimeIn::parse(&text).ok_or_else(|| {
                serde::de::Error::custom(format!(
                    "{}Datetime has wrong format. Use one of these formats instead: \
                     YYYY-MM-DDThh:mm[:ss[.uuuuuu]][+HH:MM|-HH:MM|Z].",
                    zeste::query::FOR_THE_CLIENT
                ))
            })
        }
    }

    impl zeste::query::Operand<Timestamp> for LocalDateTimeIn {
        type Null = zeste::query::NotNull;
        fn into_expr(self) -> zeste::query::Expr {
            zeste::query::Operand::<Timestamp>::into_expr(self.0)
        }
    }

    impl zeste::api::openapi::JsonSchema for LocalDateTimeIn {
        fn schema(_: &mut zeste::api::openapi::Components) -> serde_json::Value {
            serde_json::json!({
                "type": "string",
                "description": "A local time without its zone (Django's USE_TZ = False), or a time with its zone.",
                "example": "2024-03-10T18:37:54",
            })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn local_and_aware_moments_read() {
            use zeste::db::jiff;
            let _ = set_time_zone(jiff::tz::get!("Europe/Paris"));
            let at = |t: &str| LocalDateTimeIn::parse(t).map(|m| m.0.to_string());
            assert_eq!(
                at("2026-01-02T08:00:00").as_deref(),
                Some("2026-01-02T07:00:00Z")
            );
            assert_eq!(
                at("2026-01-02T08:00").as_deref(),
                Some("2026-01-02T07:00:00Z")
            );
            assert_eq!(
                at("2026-07-02T08:00:00.5").as_deref(),
                Some("2026-07-02T06:00:00.5Z")
            );
            assert_eq!(
                at("2026-01-02T08:00:00+01:00").as_deref(),
                Some("2026-01-02T07:00:00Z")
            );
            assert_eq!(
                at("2026-01-02T07:00:00Z").as_deref(),
                Some("2026-01-02T07:00:00Z")
            );
            // 02:30 does not exist on 29 March (the time after it), and
            // exists twice on 25 October (the first).
            assert_eq!(
                at("2026-03-29T02:30:00").as_deref(),
                Some("2026-03-29T01:30:00Z")
            );
            assert_eq!(
                at("2026-10-25T02:30:00").as_deref(),
                Some("2026-10-25T00:30:00Z")
            );
            assert_eq!(at("2026-01-02T08:00:00+01:00[Europe/Paris]"), None);
            assert_eq!(at("demain"), None);
        }
    }
}

pub mod duration;

pub mod ewkt {
    //! Geometries as GeoDjango writes them through a plain DRF
    //! `ModelSerializer` (without `rest_framework_gis`): DRF's generic
    //! `ModelField` calls `value_to_string`, which is GEOS's EWKT,
    //! `SRID=4326;POINT (2.35 48)`. A number is written as short as it can
    //! be read back, as GEOS does and as Rust's `{}` does for an `f64`.

    use std::fmt::Write;

    use zeste::db::geo::{Geometry, Point, Position, Shape};

    /// For `#[field(with = point_ewkt)]` on a nullable point column.
    pub fn point_ewkt(point: Option<Point>) -> Option<String> {
        point.map(|p| format!("SRID=4326;POINT ({} {})", p.lng, p.lat))
    }

    /// For `#[field(with = shape_ewkt)]` on a nullable column of any shape,
    /// read as its EWKB ([`Shape`]). One zeste cannot read is sent as `null`.
    pub fn shape_ewkt(shape: Option<Shape>) -> Option<String> {
        let geometry = Geometry::from_ewkb(&shape?.ewkb).ok()?;
        let mut out = String::from("SRID=4326;");
        write_geometry(&mut out, &geometry);
        Some(out)
    }

    /// A point a client sends, as GeoDjango reads one: WKT
    /// (`POINT(-1.55 47.21)`) or EWKT with SRID 4326; longitude first.
    pub fn parse_point(text: &str) -> Result<Point, String> {
        let wrong = || format!("Not a point: \"{text}\". Expected POINT(longitude latitude).");
        let body = text.trim();
        let body = match body.split_once(';') {
            Some((srid, rest)) if srid.trim().eq_ignore_ascii_case("SRID=4326") => rest.trim(),
            Some(_) => return Err(format!("Only SRID=4326 is accepted: \"{text}\".")),
            None => body,
        };
        let inner = body
            .get(..5)
            .filter(|p| p.eq_ignore_ascii_case("POINT"))
            .map(|_| body[5..].trim())
            .and_then(|rest| rest.strip_prefix('('))
            .and_then(|rest| rest.strip_suffix(')'))
            .ok_or_else(wrong)?;
        let mut numbers = inner.split_whitespace().map(str::parse::<f64>);
        match (numbers.next(), numbers.next(), numbers.next()) {
            (Some(Ok(lng)), Some(Ok(lat)), None)
                if (-180.0..=180.0).contains(&lng) && (-90.0..=90.0).contains(&lat) =>
            {
                Ok(Point { lng, lat })
            }
            _ => Err(wrong()),
        }
    }

    /// A position, `lng lat`.
    fn position(out: &mut String, p: &Position) {
        let _ = write!(out, "{} {}", p[0], p[1]);
    }

    /// Items in brackets, separated by `, `, each written by `each`.
    fn list<T>(out: &mut String, items: &[T], each: impl Fn(&mut String, &T)) {
        out.push('(');
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            each(out, item);
        }
        out.push(')');
    }

    /// A list of lists of positions: a polygon's rings, or a
    /// multilinestring's lines.
    fn rings(out: &mut String, rings: &[Vec<Position>]) {
        list(out, rings, |out, ring| list(out, ring, position));
    }

    /// A geometry in WKT, as GEOS writes it.
    fn write_geometry(out: &mut String, geometry: &Geometry) {
        match geometry {
            Geometry::Point(p) => {
                out.push_str("POINT (");
                position(out, p);
                out.push(')');
            }
            Geometry::LineString(ps) => {
                out.push_str("LINESTRING ");
                list(out, ps, position);
            }
            Geometry::Polygon(rs) => {
                out.push_str("POLYGON ");
                rings(out, rs);
            }
            // GEOS writes each point of a multipoint in its own brackets.
            Geometry::MultiPoint(ps) => {
                out.push_str("MULTIPOINT ");
                list(out, ps, |out, p| {
                    out.push('(');
                    position(out, p);
                    out.push(')');
                });
            }
            Geometry::MultiLineString(ls) => {
                out.push_str("MULTILINESTRING ");
                rings(out, ls);
            }
            Geometry::MultiPolygon(polys) => {
                out.push_str("MULTIPOLYGON ");
                list(out, polys, |out, poly| rings(out, poly));
            }
            Geometry::GeometryCollection(gs) => {
                out.push_str("GEOMETRYCOLLECTION ");
                list(out, gs, write_geometry);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn as_geos_writes_and_reads_them() {
            // What GEOS (a real Django application's) printed for the same points.
            assert_eq!(
                point_ewkt(Some(Point {
                    lng: -1.5536,
                    lat: 47.2184
                }))
                .unwrap(),
                "SRID=4326;POINT (-1.5536 47.2184)"
            );
            assert_eq!(
                point_ewkt(Some(Point {
                    lng: 2.35,
                    lat: 48.0
                }))
                .unwrap(),
                "SRID=4326;POINT (2.35 48)"
            );
            let mut out = String::new();
            write_geometry(
                &mut out,
                &Geometry::Polygon(vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 0.0]]]),
            );
            assert_eq!(out, "POLYGON ((0 0, 1 0, 1 1, 0 0))");
            assert_eq!(
                parse_point("POINT(-1.55 47.21)").unwrap(),
                Point {
                    lng: -1.55,
                    lat: 47.21
                }
            );
            assert_eq!(
                parse_point("SRID=4326;point (2 48)").unwrap(),
                Point {
                    lng: 2.0,
                    lat: 48.0
                }
            );
            assert!(parse_point("POINT(200 0)").is_err());
            assert!(parse_point("SRID=2154;POINT (2 48)").is_err());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::time::*;

    #[test]
    fn local_times_as_django_writes_them() {
        use zeste::db::jiff;
        set_time_zone(jiff::tz::get!("Europe/Paris"));
        let written = |utc: &str| serde_json::to_string(&local(utc.parse().unwrap())).unwrap();
        // Summer: UTC+2; winter: UTC+1; microseconds only when there are some.
        assert_eq!(
            written("2015-06-26T09:49:31.941379Z"),
            r#""2015-06-26T11:49:31.941379""#
        );
        assert_eq!(written("2023-01-09T12:52:00Z"), r#""2023-01-09T13:52:00""#);
    }
}
