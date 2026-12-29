//! [`Interval`]: an `interval` column, a length of time (Django's
//! `DurationField`, a `timedelta`), over a `jiff::SignedDuration`.
//!
//! PostgreSQL holds an interval as months, days and microseconds; zeste
//! reads a month as 30 days and a day as 24 hours (as psycopg does for
//! Django), and writes days and microseconds. On the wire it is ISO 8601
//! (`P1DT2H30M`); read, ISO 8601, Django's (`1 02:30:00`) and
//! PostgreSQL's (`1 day 02:30:00`) forms are all taken (`text.rs`).
//! Its binary form is `postgres.rs`'s (feature `postgres`).

#[cfg(feature = "postgres")]
mod postgres;
mod text;

use std::fmt;
use std::ops::Deref;

use jiff::SignedDuration;

use crate::sql_type::SqlType;
use crate::value::{ToValue, Value};

/// A length of time, as an `interval` column holds it: a
/// `jiff::SignedDuration`, negative or not (`arrives_at - departs_at`).
/// `Interval::minutes(5)`, `Interval::from(delta)`; `*interval` is the
/// `SignedDuration`.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Interval(pub SignedDuration);

/// Microseconds in a day.
const DAY: i64 = 86_400_000_000;

impl Interval {
    /// So many microseconds.
    pub fn microseconds(n: i64) -> Self {
        Interval(SignedDuration::from_micros(n))
    }

    /// So many seconds.
    pub fn seconds(n: i64) -> Self {
        Interval(SignedDuration::from_secs(n))
    }

    /// So many minutes.
    pub fn minutes(n: i64) -> Self {
        Interval(SignedDuration::from_mins(n))
    }

    /// So many hours.
    pub fn hours(n: i64) -> Self {
        Interval(SignedDuration::from_hours(n))
    }

    /// So many days of 24 hours.
    pub fn days(n: i64) -> Self {
        Interval(SignedDuration::from_secs(n.saturating_mul(86_400)))
    }

    /// The length in microseconds (saturated past ±292,000 years).
    pub fn as_microseconds(self) -> i64 {
        i64::try_from(self.0.as_micros()).unwrap_or(match self.0.is_negative() {
            true => i64::MIN,
            false => i64::MAX,
        })
    }

    /// PostgreSQL's three parts, as zeste writes them: (whole days, the
    /// microseconds left, of the days' sign).
    pub fn days_and_microseconds(self) -> (i64, i64) {
        let micros = self.as_microseconds();
        (micros / DAY, micros % DAY)
    }

    /// From PostgreSQL's three parts: a month is 30 days, a day 24 hours.
    pub fn from_parts(months: i32, days: i32, micros: i64) -> Self {
        let days = i64::from(months) * 30 + i64::from(days);
        Interval::microseconds(days.saturating_mul(DAY).saturating_add(micros))
    }
}

impl From<SignedDuration> for Interval {
    fn from(delta: SignedDuration) -> Self {
        Interval(delta)
    }
}

impl From<Interval> for SignedDuration {
    fn from(interval: Interval) -> Self {
        interval.0
    }
}

impl Deref for Interval {
    type Target = SignedDuration;
    fn deref(&self) -> &SignedDuration {
        &self.0
    }
}

/// ISO 8601: `P1DT2H30M`, `-PT5M`, `PT0.25S`, `PT0S`.
impl fmt::Display for Interval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&text::iso(*self))
    }
}

/// `Interval(PT2H30M)`: its ISO 8601 text, not jiff's friendly
/// `2h 30m`.
impl fmt::Debug for Interval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Interval({self})")
    }
}

impl ToValue for Interval {
    fn to_value(self) -> Value {
        Value::Interval(self)
    }
}

impl SqlType for Interval {
    const SQL: &'static str = "interval";
}

impl serde::Serialize for Interval {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Interval {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests;
