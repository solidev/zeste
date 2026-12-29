//! A client's dates, read strictly: one format per type, the one zeste
//! writes, where jiff reads many (a day without its dashes, an offset
//! dropped after a local time, `:60` as `:59`).
//!
//! | Type | Read |
//! | --- | --- |
//! | `Date` | `2026-01-02` |
//! | `Time` | `08:00`, `08:00:30`, `08:00:30.5` (1 to 9 digits) |
//! | `DateTime` | a `Date`, `T` or a space, a `Time`; no offset |
//! | `Timestamp` | a `DateTime`, then `Z` or `+01:00` |
//!
//! zeste reads its inputs, filters and parameters so, with nothing to
//! write. An application reads a text of its own with [`date`], [`time`],
//! [`date_time`] and [`timestamp`], and a serde field zeste does not reach
//! with `#[serde(with = "zeste::api::dates::strict")]` ([`strict`]).
//!
//! The formats are in `format.rs`, serde's side in `strict.rs`.

mod format;
pub mod strict;
#[cfg(test)]
mod tests;

use std::str::FromStr;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};

use crate::Msg;
use format::Format;

/// A day, `2026-01-02`; otherwise the sentence that says the format.
pub fn date(text: &str) -> Result<Date, Msg> {
    read(text, Format::Date)
}

/// A time of day, `08:00`, `08:00:30` or `08:00:30.5`.
pub fn time(text: &str) -> Result<Time, Msg> {
    read(text, Format::Time)
}

/// A local date and time, `2026-01-02T08:00:30` (or with a space): an
/// offset after it is refused, not dropped.
pub fn date_time(text: &str) -> Result<DateTime, Msg> {
    read(text, Format::DateTime)
}

/// A moment, `2026-01-02T08:00:30Z` or `2026-01-02T08:00:30+01:00`.
pub fn timestamp(text: &str) -> Result<Timestamp, Msg> {
    read(text, Format::Timestamp)
}

/// `text` read by jiff once it has the format.
fn read<T: FromStr>(text: &str, format: Format) -> Result<T, Msg> {
    match format.fits(text) {
        true => text.parse().map_err(|_| format.message()),
        false => Err(format.message()),
    }
}

/// What is said of a parameter that does not read as a `T`: a date's
/// format, `otherwise` for another type.
pub(crate) fn message<T>(otherwise: Msg) -> Msg {
    match Format::of::<T>() {
        Some(format) => format.message(),
        None => Format::listed::<T>().map_or(otherwise, Format::list_message),
    }
}

/// The same for a comma-separated list of `T`s.
pub(crate) fn list_message<T>(otherwise: Msg) -> Msg {
    Format::of::<T>().map_or(otherwise, Format::list_message)
}

/// The sentence of serde's `error` when it is a date's: its text is all
/// that is left of it. A text without the format, or a value that is no
/// text (`invalid type: integer `3`, expected a date as YYYY-MM-DD`).
pub(crate) fn refused(error: &str) -> Option<Msg> {
    let error = error.split(" at line ").next()?;
    Format::ALL.into_iter().find_map(|format| {
        let message = format.message();
        let no_text = error
            .strip_suffix(format.expected())
            .is_some_and(|start| start.ends_with(", expected "));
        (no_text || error == message.english()).then_some(message)
    })
}

/// `text` read with its type's `FromStr`, a date's text strictly: what
/// zeste reads a query parameter, a path's segment and a page's form field
/// with. The error is the type's own.
pub fn parse<T: FromStr>(text: &str) -> Result<T, T::Err> {
    match Format::of::<T>() {
        // jiff's error can only come from jiff: that of no text at all.
        Some(format) if !format.fits(text) => "".parse(),
        _ => text.parse(),
    }
}

/// A moment as RFC 3339 writes it (`2026-11-16T09:30:00.5+01:00`, `…Z`):
/// jiff's own reading also takes a zone's name after it, an offset of hours
/// only, a time without its seconds.
#[doc(hidden)]
pub fn rfc3339(text: &str) -> Option<Timestamp> {
    let zone = text
        .get(19..)?
        .trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = zone.len() == 6 && zone.as_bytes()[3] == b':';
    match zone.eq_ignore_ascii_case("z") || offset {
        true => text.parse().ok(),
        false => None,
    }
}
