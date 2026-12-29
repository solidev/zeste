//! The values a cursor holds: read from a page's edge row by the SQL type
//! of each ordering column ([`read_value`]), each tagged by a letter of its
//! kind, and bound back from the cursor's JSON ([`value_of`]), a value of
//! the wrong kind refusing the cursor.

use jiff::civil::{DateTime, Time};
use jiff::tz::TimeZone;
use serde_json::json;
use zeste_db::Row;
use zeste_db::postgres_types::Type;
use zeste_query::Value;

use crate::error::ApiError;

/// The value of column `i` of a row, as a cursor carries it: its kind and
/// its JSON.
pub(super) fn read_value(
    row: &Row,
    i: usize,
    ordering: &str,
) -> Result<(char, serde_json::Value), ApiError> {
    fn get<'a, T: zeste_db::postgres_types::FromSql<'a>>(
        row: &'a Row,
        i: usize,
    ) -> Result<Option<T>, ApiError> {
        row.try_get::<_, Option<T>>(i)
            .map_err(|e| ApiError::Internal(format!("a cursor's value: {e}")))
    }
    let ty = row.columns()[i].type_().clone();
    let read = match ty {
        Type::BOOL => ('b', get::<bool>(row, i)?.map(|v| json!(v))),
        Type::INT2 => ('i', get::<i16>(row, i)?.map(|v| json!(v))),
        Type::INT4 => ('i', get::<i32>(row, i)?.map(|v| json!(v))),
        Type::INT8 => ('i', get::<i64>(row, i)?.map(|v| json!(v))),
        Type::FLOAT4 => ('f', get::<f32>(row, i)?.map(|v| json!(v))),
        Type::FLOAT8 => ('f', get::<f64>(row, i)?.map(|v| json!(v))),
        Type::DATE => (
            'd',
            get::<jiff::civil::Date>(row, i)?.map(|v| json!(v.to_string())),
        ),
        Type::TIMESTAMPTZ => (
            's',
            get::<jiff::Timestamp>(row, i)?
                .map(|v| json!(format!("{}Z", local_text(TimeZone::UTC.to_datetime(v))))),
        ),
        Type::TIMESTAMP => ('l', get::<DateTime>(row, i)?.map(|v| json!(local_text(v)))),
        Type::TIME => ('h', get::<Time>(row, i)?.map(|v| json!(time_text(v)))),
        Type::INTERVAL => (
            'v',
            get::<zeste_query::Interval>(row, i)?.map(|v| json!(v.to_string())),
        ),
        Type::UUID => (
            'u',
            get::<zeste_query::uuid::Uuid>(row, i)?.map(|v| json!(v.to_string())),
        ),
        #[cfg(feature = "decimal")]
        Type::NUMERIC => (
            'n',
            get::<zeste_db::types::Decimal>(row, i)?.map(|v| json!(v.to_string())),
        ),
        // A text, and the enums of choices, which are texts in SQL.
        ref ty if <String as zeste_db::postgres_types::FromSql>::accepts(ty) => {
            ('t', get::<String>(row, i)?.map(|v| json!(v)))
        }
        // A PostgreSQL enum, by its label: bound back in the enum's binary
        // form (its label), compared in the enum's order.
        ref ty if matches!(ty.kind(), zeste_db::postgres_types::Kind::Enum(_)) => (
            'e',
            get::<zeste_db::types::EnumValue>(row, i)?.map(|v| json!(v.0)),
        ),
        ty => {
            return Err(ApiError::Internal(format!(
                "the ordering `{ordering}` orders by a value of type `{ty}`, which a cursor \
                 cannot hold (integers, numbers, texts, enums, dates, timestamps, times, intervals, uuids, booleans): \
                 `zeste check` says which ordering names a cursor cannot follow"
            )));
        }
    };
    Ok((read.0, read.1.unwrap_or(serde_json::Value::Null)))
}

/// A local time as a cursor writes it: `2026-11-16T09:30:00.250`.
fn local_text(at: DateTime) -> String {
    format!("{}T{}", at.date(), time_text(at.time()))
}

/// A time of day as a cursor writes it, its fraction by groups of three
/// digits, none when it has none: a cursor's text does not depend on the
/// crate that writes the dates.
fn time_text(time: Time) -> String {
    let format = match time.subsec_nanosecond() {
        0 => "%H:%M:%S",
        n if n % 1_000_000 == 0 => "%H:%M:%S%.3f",
        n if n % 1_000 == 0 => "%H:%M:%S%.6f",
        _ => "%H:%M:%S%.9f",
    };
    time.strftime(format).to_string()
}

/// A cursor's value, by its kind: `None` when it is not one.
pub(super) fn value_of(kind: char, value: &serde_json::Value) -> Option<Value> {
    if value.is_null() {
        return Some(Value::Null);
    }
    Some(match kind {
        'b' => Value::Bool(value.as_bool()?),
        'i' => Value::Int(value.as_i64()?),
        'f' => Value::Float(value.as_f64()?),
        't' => Value::Text(value.as_str()?.to_owned()),
        'd' => Value::Date(value.as_str()?.parse().ok()?),
        's' => Value::Timestamp(value.as_str()?.parse().ok()?),
        'l' => {
            Value::LocalTimestamp(DateTime::strptime("%Y-%m-%dT%H:%M:%S%.f", value.as_str()?).ok()?)
        }
        'h' => Value::Time(Time::strptime("%H:%M:%S%.f", value.as_str()?).ok()?),
        'v' => Value::Interval(value.as_str()?.parse().ok()?),
        'u' => Value::Uuid(value.as_str()?.parse().ok()?),
        // An enum's binary form is its label.
        'e' => Value::Binary(value.as_str()?.as_bytes().to_vec()),
        #[cfg(feature = "decimal")]
        'n' => Value::Decimal(value.as_str()?.parse().ok()?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_by_groups_of_three_digits() {
        let text = |t: &str| local_text(t.parse().unwrap());
        for (sent, written) in [
            ("2026-11-16T09:30:00", "2026-11-16T09:30:00"),
            ("2026-11-16T09:30:00.5", "2026-11-16T09:30:00.500"),
            ("2026-11-16T09:30:00.1234", "2026-11-16T09:30:00.123400"),
            ("2026-11-16T09:30:00.000001", "2026-11-16T09:30:00.000001"),
        ] {
            assert_eq!(text(sent), written);
            // And read back, as a moment and as a local time.
            let local: DateTime = sent.parse().unwrap();
            let at = TimeZone::UTC.to_timestamp(local).unwrap();
            assert_eq!(value_of('l', &json!(written)), Some(local.into()));
            let moment = json!(format!("{written}Z"));
            assert_eq!(value_of('s', &moment), Some(at.into()));
        }
    }
}
