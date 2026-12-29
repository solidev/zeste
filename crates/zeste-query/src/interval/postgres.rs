//! An interval's binary form: 8 bytes of microseconds, 4 of days, 4 of
//! months, big-endian. Read with a month of 30 days; written as days and
//! microseconds.

use std::error::Error;

use bytes::{BufMut, BytesMut};
use postgres_types::{FromSql, IsNull, ToSql, Type, to_sql_checked};

use super::Interval;

type Boxed = Box<dyn Error + Sync + Send>;

impl<'a> FromSql<'a> for Interval {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        let bytes: [u8; 16] = raw
            .try_into()
            .map_err(|_| format!("an interval of {} bytes, not 16", raw.len()))?;
        let [
            m0,
            m1,
            m2,
            m3,
            m4,
            m5,
            m6,
            m7,
            d0,
            d1,
            d2,
            d3,
            n0,
            n1,
            n2,
            n3,
        ] = bytes;
        let micros = i64::from_be_bytes([m0, m1, m2, m3, m4, m5, m6, m7]);
        let days = i32::from_be_bytes([d0, d1, d2, d3]);
        let months = i32::from_be_bytes([n0, n1, n2, n3]);
        Ok(Interval::from_parts(months, days, micros))
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::INTERVAL
    }
}

impl ToSql for Interval {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        let (days, micros) = self.days_and_microseconds();
        let days = i32::try_from(days).map_err(|_| "an interval of too many days")?;
        out.put_i64(micros);
        out.put_i32(days);
        out.put_i32(0);
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::INTERVAL
    }

    to_sql_checked!();
}
