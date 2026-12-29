//! Django's durations: a `DurationField` as DRF writes it, `[-]D
//! HH:MM:SS[.uuuuuu]` (`1 02:30:00`, `-1 23:55:00` for minus five
//! minutes), where zeste writes an [`Interval`] as ISO 8601. A serializer
//! field converts it: `#[field(with = as_django)]`. What a client sends
//! is read in any form (an `Interval` reads Django's already).

use serde::{Serialize, Serializer};

use zeste::db::types::Interval;

/// An interval, written as Django writes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DjangoDuration(pub Interval);

/// Microseconds in a day.
const DAY: i64 = 86_400_000_000;

impl DjangoDuration {
    /// Python's `duration_string`: the days (rounded down, as a
    /// `timedelta` holds them) when there are some, the time of the day
    /// left, its microseconds when there are some.
    pub fn text(self) -> String {
        let micros = self.0.as_microseconds();
        let days = micros.div_euclid(DAY);
        let rest = micros.rem_euclid(DAY);
        let (seconds, fraction) = (rest / 1_000_000, rest % 1_000_000);
        let mut text = format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        if days != 0 {
            text = format!("{days} {text}");
        }
        if fraction != 0 {
            text.push_str(&format!(".{fraction:06}"));
        }
        text
    }
}

impl Serialize for DjangoDuration {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text())
    }
}

/// Read back from an answer (a test's typed call), in any form.
impl<'de> serde::Deserialize<'de> for DjangoDuration {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Interval::deserialize(deserializer).map(DjangoDuration)
    }
}

impl zeste::api::openapi::JsonSchema for DjangoDuration {
    /// Django's form is no JSON Schema format.
    fn schema(_: &mut zeste::api::openapi::Components) -> serde_json::Value {
        serde_json::json!({
            "type": "string",
            "description": "A duration as Django writes it: [-]D HH:MM:SS[.uuuuuu].",
            "example": "1 02:30:00",
        })
    }
}

/// For `#[field(with = as_django)]` on a non-null interval column.
pub fn as_django(interval: Interval) -> DjangoDuration {
    DjangoDuration(interval)
}

/// For `#[field(with = as_django_opt)]` on a nullable one.
pub fn as_django_opt(interval: Option<Interval>) -> Option<DjangoDuration> {
    interval.map(DjangoDuration)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_as_django_writes_it() {
        let text = |i: Interval| DjangoDuration(i).text();
        assert_eq!(text(Interval::minutes(150)), "02:30:00");
        assert_eq!(text(Interval::minutes(26 * 60 + 30)), "1 02:30:00");
        assert_eq!(text(Interval::minutes(-5)), "-1 23:55:00");
        assert_eq!(text(Interval::microseconds(1_250_000)), "00:00:01.250000");
        assert_eq!(text(Interval::default()), "00:00:00");
        for i in [
            Interval::minutes(-5),
            Interval::microseconds(1_250_000),
            Interval::days(3),
        ] {
            assert_eq!(text(i).parse::<Interval>(), Ok(i));
        }
    }
}
