//! pgvector's columns: `vector` (4-byte floats) and `halfvec` (2-byte
//! floats), with or without a dimension. Both are held as `f32` in Rust;
//! a `halfvec` is rounded to 2 bytes when it is written. The distances
//! between them are in `zeste::query::vector`.
//!
//! The binary form of both: the dimension (`u16`), two unused bytes, then
//! the values, big endian.

use bytes::{BufMut, BytesMut};
use serde::{Deserialize, Serialize};
use tokio_postgres::types::{FromSql, IsNull, Kind, ToSql, Type, to_sql_checked};
use zeste_query::{ToValue, Value};

use super::{Boxed, binary};

/// A `vector` of pgvector (`vector(1024)`, or `vector` without a
/// dimension): its values. pgvector-python's `VectorField`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Vector(pub Vec<f32>);

/// A `halfvec` of pgvector: half the size of a [`Vector`] on disk and in
/// its indexes (up to 4,000 dimensions indexed), each value rounded to a
/// 2-byte float when written. pgvector-python's `HalfVectorField`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HalfVec(pub Vec<f32>);

/// The type of a parameter: the server reads its binary form by name.
fn named(name: &str) -> Type {
    Type::new(name.into(), 0, Kind::Simple, String::new())
}

/// The values of a binary vector, each `width` bytes, read by `value`.
fn values<const W: usize>(raw: &[u8], value: fn([u8; W]) -> f32) -> Result<Vec<f32>, Boxed> {
    let head: [u8; 2] = raw.get(0..2).ok_or("truncated vector")?.try_into()?;
    let dimensions = usize::from(u16::from_be_bytes(head));
    let body = raw.get(4..).ok_or("truncated vector")?;
    if body.len() != dimensions * W {
        return Err("truncated vector".into());
    }
    Ok(body.as_chunks::<W>().0.iter().map(|b| value(*b)).collect())
}

/// The dimension and the two unused bytes, before the values.
fn head(out: &mut BytesMut, len: usize) -> Result<(), Boxed> {
    out.put_u16(u16::try_from(len)?);
    out.put_u16(0);
    Ok(())
}

impl ToValue for Vector {
    fn to_value(self) -> Value {
        binary(&self, &named("vector"))
    }
}

impl<'a> FromSql<'a> for Vector {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        Ok(Vector(values(raw, f32::from_be_bytes)?))
    }

    fn accepts(ty: &Type) -> bool {
        ty.name() == "vector"
    }
}

impl ToSql for Vector {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        head(out, self.0.len())?;
        for value in &self.0 {
            out.put_f32(*value);
        }
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        ty.name() == "vector"
    }

    to_sql_checked!();
}

impl ToValue for HalfVec {
    fn to_value(self) -> Value {
        binary(&self, &named("halfvec"))
    }
}

impl<'a> FromSql<'a> for HalfVec {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        let half = |b: [u8; 2]| half::f16::from_be_bytes(b).to_f32();
        Ok(HalfVec(values(raw, half)?))
    }

    fn accepts(ty: &Type) -> bool {
        ty.name() == "halfvec"
    }
}

impl ToSql for HalfVec {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        head(out, self.0.len())?;
        for value in &self.0 {
            out.put_slice(&half::f16::from_f32(*value).to_be_bytes());
        }
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        ty.name() == "halfvec"
    }

    to_sql_checked!();
}

impl From<Vector> for HalfVec {
    fn from(v: Vector) -> Self {
        HalfVec(v.0)
    }
}

impl From<HalfVec> for Vector {
    fn from(v: HalfVec) -> Self {
        Vector(v.0)
    }
}

impl zeste_query::vector::VectorType for Vector {
    const SQL_NAME: &'static str = "vector";
    const OPS: [&'static str; 4] = [
        "vector_l2_ops",
        "vector_cosine_ops",
        "vector_ip_ops",
        "vector_l1_ops",
    ];

    fn values(&self) -> &[f32] {
        &self.0
    }

    fn from_values(values: Vec<f32>) -> Self {
        Self(values)
    }
}

impl zeste_query::vector::VectorType for HalfVec {
    const SQL_NAME: &'static str = "halfvec";
    const OPS: [&'static str; 4] = [
        "halfvec_l2_ops",
        "halfvec_cosine_ops",
        "halfvec_ip_ops",
        "halfvec_l1_ops",
    ];

    fn values(&self) -> &[f32] {
        &self.0
    }

    fn from_values(values: Vec<f32>) -> Self {
        Self(values)
    }
}

/// A borrowed vector compared with a column: `.cosine_distance(&query)`,
/// the query's vector kept for the next search.
impl zeste_query::path::Operand<Vector> for &Vector {
    type Null = zeste_query::path::NotNull;
    fn into_expr(self) -> zeste_query::expr::Expr {
        zeste_query::expr::Expr::Lit(self.clone().to_value())
    }
}

/// The same for a `halfvec` column.
impl zeste_query::path::Operand<HalfVec> for &HalfVec {
    type Null = zeste_query::path::NotNull;
    fn into_expr(self) -> zeste_query::expr::Expr {
        zeste_query::expr::Expr::Lit(self.clone().to_value())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip<T: ToSql + for<'a> FromSql<'a>>(value: &T, ty: &Type) -> T {
        let mut out = BytesMut::new();
        value.to_sql(ty, &mut out).unwrap();
        T::from_sql(ty, &out).unwrap()
    }

    #[test]
    fn half_vectors_round_trip_rounded_to_two_bytes() {
        let value = HalfVec(vec![1.0, -0.5, 3.25, 0.1]);
        let back = round_trip(&value, &named("halfvec"));
        assert_eq!(back.0[..3], [1.0, -0.5, 3.25]);
        assert!((back.0[3] - 0.1).abs() < 1e-3);
    }

    #[test]
    fn truncated_half_vectors_are_refused() {
        assert!(HalfVec::from_sql(&named("halfvec"), &[0, 2, 0, 0, 0, 0]).is_err());
    }
}
