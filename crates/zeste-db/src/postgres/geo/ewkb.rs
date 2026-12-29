//! EWKB, PostGIS's binary form of a geometry: read by `Reader` into a
//! [`Geometry`], written by [`Geometry::to_ewkb`].
//!
//! A geometry is a byte-order flag, a type word (its high bits announce an
//! SRID, a Z, an M), the SRID if announced, then its coordinates or its
//! parts, each a geometry of its own without the SRID.

use super::{Geometry, Position};

pub(super) const HAS_SRID: u32 = 0x2000_0000;

pub(super) const WKB_POINT: u32 = 1;

const WKB_LINESTRING: u32 = 2;

const WKB_POLYGON: u32 = 3;

const WKB_MULTIPOINT: u32 = 4;

const WKB_MULTILINESTRING: u32 = 5;

const WKB_MULTIPOLYGON: u32 = 6;

const WKB_COLLECTION: u32 = 7;

pub(super) const HAS_Z: u32 = 0x8000_0000;

const HAS_M: u32 = 0x4000_0000;

/// Reads EWKB (or ISO WKB with Z and M type numbers).
struct Reader<'a> {
    raw: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let bytes = self
            .raw
            .get(self.at..self.at + N)
            .and_then(|b| b.try_into().ok())
            .ok_or("truncated geometry")?;
        self.at += N;
        Ok(bytes)
    }

    /// One geometry, its parts read as geometries of their own (each with
    /// its byte order and type word).
    fn geometry(&mut self) -> Result<Geometry, String> {
        let header = self.header()?;
        Ok(match header.base {
            WKB_POINT => Geometry::Point(self.position(&header)?),
            WKB_LINESTRING => Geometry::LineString(self.positions(&header)?),
            WKB_POLYGON => Geometry::Polygon(self.rings(&header)?),
            WKB_MULTIPOINT => {
                Geometry::MultiPoint(only(self.parts(&header)?, "multipoint", |g| match g {
                    Geometry::Point(p) => Some(p),
                    _ => None,
                })?)
            }
            WKB_MULTILINESTRING => Geometry::MultiLineString(only(
                self.parts(&header)?,
                "multilinestring",
                |g| match g {
                    Geometry::LineString(l) => Some(l),
                    _ => None,
                },
            )?),
            WKB_MULTIPOLYGON => {
                Geometry::MultiPolygon(only(self.parts(&header)?, "multipolygon", |g| match g {
                    Geometry::Polygon(p) => Some(p),
                    _ => None,
                })?)
            }
            WKB_COLLECTION => Geometry::GeometryCollection(self.parts(&header)?),
            other => return Err(format!("unknown WKB type {other}")),
        })
    }

    /// The byte order and the type word, and the SRID skipped if there is
    /// one.
    fn header(&mut self) -> Result<Header, String> {
        let little = match self.take::<1>()?[0] {
            0 => false,
            1 => true,
            other => return Err(format!("unknown byte order {other}")),
        };
        let kind = self.u32(little)?;
        if kind & HAS_SRID != 0 {
            self.u32(little)?;
        }
        // EWKB flags, or ISO's thousands (1001 is a point with Z).
        let iso = (kind & 0x0fff_ffff) / 1000;
        let base = (kind & 0x0fff_ffff) % 1000;
        let dims = 2
            + usize::from(kind & HAS_Z != 0 || iso == 1 || iso == 3)
            + usize::from(kind & HAS_M != 0 || iso == 2 || iso == 3);
        Ok(Header { little, base, dims })
    }

    fn u32(&mut self, little: bool) -> Result<u32, String> {
        let b = self.take::<4>()?;
        Ok(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }

    fn position(&mut self, header: &Header) -> Result<Position, String> {
        let mut values = (0..header.dims).map(|_| {
            self.take::<8>().map(|b| match header.little {
                true => f64::from_le_bytes(b),
                false => f64::from_be_bytes(b),
            })
        });
        // Z and M, when there, are read and dropped.
        let out = [
            values.next().ok_or("truncated geometry")??,
            values.next().ok_or("truncated geometry")??,
        ];
        for value in values {
            value?;
        }
        Ok(out)
    }

    fn positions(&mut self, header: &Header) -> Result<Vec<Position>, String> {
        let n = self.u32(header.little)? as usize;
        (0..n).map(|_| self.position(header)).collect()
    }

    fn rings(&mut self, header: &Header) -> Result<Vec<Vec<Position>>, String> {
        let n = self.u32(header.little)? as usize;
        (0..n).map(|_| self.positions(header)).collect()
    }

    fn parts(&mut self, header: &Header) -> Result<Vec<Geometry>, String> {
        let n = self.u32(header.little)? as usize;
        (0..n).map(|_| self.geometry()).collect()
    }
}

/// What a geometry's type word says: its byte order, its type (without
/// the flags), and how many coordinates a position has (2 to 4).
struct Header {
    little: bool,
    base: u32,
    dims: usize,
}

/// The parts of a multi-geometry, each of the one kind it holds.
fn only<T>(
    parts: Vec<Geometry>,
    what: &str,
    kind: impl Fn(Geometry) -> Option<T>,
) -> Result<Vec<T>, String> {
    parts
        .into_iter()
        .map(|g| kind(g).ok_or_else(|| format!("a {what} of something else")))
        .collect()
}

impl Geometry {
    /// From EWKB.
    pub fn from_ewkb(raw: &[u8]) -> Result<Geometry, String> {
        Reader { raw, at: 0 }.geometry()
    }

    /// As EWKB, little endian, the SRID 4326 on the outer geometry.
    pub fn to_ewkb(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out, true);
        out
    }

    fn write(&self, out: &mut Vec<u8>, srid: bool) {
        let kind = match self {
            Geometry::Point(_) => WKB_POINT,
            Geometry::LineString(_) => WKB_LINESTRING,
            Geometry::Polygon(_) => WKB_POLYGON,
            Geometry::MultiPoint(_) => WKB_MULTIPOINT,
            Geometry::MultiLineString(_) => WKB_MULTILINESTRING,
            Geometry::MultiPolygon(_) => WKB_MULTIPOLYGON,
            Geometry::GeometryCollection(_) => WKB_COLLECTION,
        };
        out.push(1);
        out.extend_from_slice(&(kind | if srid { HAS_SRID } else { 0 }).to_le_bytes());
        if srid {
            out.extend_from_slice(&4326u32.to_le_bytes());
        }
        let count = |out: &mut Vec<u8>, n: usize| out.extend_from_slice(&(n as u32).to_le_bytes());
        let position = |out: &mut Vec<u8>, p: &Position| {
            out.extend_from_slice(&p[0].to_le_bytes());
            out.extend_from_slice(&p[1].to_le_bytes());
        };
        let positions = |out: &mut Vec<u8>, ps: &[Position]| {
            count(out, ps.len());
            ps.iter().for_each(|p| position(out, p));
        };
        match self {
            Geometry::Point(p) => position(out, p),
            Geometry::LineString(ps) => positions(out, ps),
            Geometry::Polygon(rings) => {
                count(out, rings.len());
                rings.iter().for_each(|r| positions(out, r));
            }
            Geometry::MultiPoint(ps) => {
                count(out, ps.len());
                ps.iter()
                    .for_each(|p| Geometry::Point(*p).write(out, false));
            }
            Geometry::MultiLineString(lines) => {
                count(out, lines.len());
                lines
                    .iter()
                    .for_each(|l| Geometry::LineString(l.clone()).write(out, false));
            }
            Geometry::MultiPolygon(polygons) => {
                count(out, polygons.len());
                polygons
                    .iter()
                    .for_each(|p| Geometry::Polygon(p.clone()).write(out, false));
            }
            Geometry::GeometryCollection(parts) => {
                count(out, parts.len());
                parts.iter().for_each(|g| g.write(out, false));
            }
        }
    }
}
