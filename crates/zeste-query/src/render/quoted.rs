//! What is written in the SQL itself, never sent as a parameter: a text of
//! the program, a time zone.

use jiff::tz::TimeZone;

use crate::error::Error;

/// `'text'`, its quotes doubled.
pub(super) fn text(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// A zone as `AT TIME ZONE` takes it: `'Europe/Paris'`, or an offset
/// (`INTERVAL '7200 seconds'`). A zone of neither kind (rules of one's own,
/// `TimeZone::posix`) is an error in words.
pub(super) fn zone(zone: &TimeZone) -> Result<String, Error> {
    if let Some(name) = zone.iana_name() {
        return Ok(self::text(name));
    }
    match zone.to_fixed_offset() {
        Ok(offset) if !zone.is_unknown() => Ok(format!("INTERVAL '{} seconds'", offset.seconds())),
        _ => Err(Error::Unsupported(
            "`in_zone` takes a zone the database knows: a named one \
             (`jiff::tz::get!(\"Europe/Paris\")`) or a fixed offset, not rules of one's own"
                .to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_as_the_database_reads_them() {
        let sql = |z: TimeZone| zone(&z);
        assert_eq!(
            sql(jiff::tz::get!("Europe/Paris")),
            Ok("'Europe/Paris'".into())
        );
        assert_eq!(sql(TimeZone::UTC), Ok("'UTC'".into()));
        let west = TimeZone::fixed(jiff::tz::offset(-3));
        assert_eq!(sql(west), Ok("INTERVAL '-10800 seconds'".into()));
        assert!(sql(TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()).is_err());
        assert!(sql(TimeZone::unknown()).is_err());
    }
}
