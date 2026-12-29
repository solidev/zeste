//! The one format of each date type, checked on the text before jiff
//! reads it: the shape here, the values (a 30th of February) by jiff.

use std::any::type_name;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};

use crate::{CommaList, Msg};

/// A type of jiff's read from a client, by the format of its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Date,
    Time,
    DateTime,
    Timestamp,
}

impl Format {
    pub(super) const ALL: [Format; 4] = [
        Format::Date,
        Format::Time,
        Format::DateTime,
        Format::Timestamp,
    ];

    /// The format of `T`, when it is one of jiff's types. Told by its
    /// name: a serde visitor's value is not `'static`, so has no `TypeId`.
    pub(super) fn of<T: ?Sized>() -> Option<Format> {
        let name = type_name::<T>();
        Format::ALL.into_iter().find(|f| f.type_name() == name)
    }

    fn type_name(self) -> &'static str {
        match self {
            Format::Date => type_name::<Date>(),
            Format::Time => type_name::<Time>(),
            Format::DateTime => type_name::<DateTime>(),
            Format::Timestamp => type_name::<Timestamp>(),
        }
    }

    /// The format of the dates that `T` lists, when it is a [`CommaList`]
    /// of them.
    pub(super) fn listed<T>() -> Option<Format> {
        let name = type_name::<T>();
        Format::ALL.into_iter().find(|format| {
            name == match format {
                Format::Date => type_name::<CommaList<Date>>(),
                Format::Time => type_name::<CommaList<Time>>(),
                Format::DateTime => type_name::<CommaList<DateTime>>(),
                Format::Timestamp => type_name::<CommaList<Timestamp>>(),
            }
        })
    }

    /// What a client is told of a text without the format.
    pub(super) fn message(self) -> Msg {
        match self {
            Format::Date => Msg::DateFormat,
            Format::Time => Msg::TimeFormat,
            Format::DateTime => Msg::DateTimeFormat,
            Format::Timestamp => Msg::TimestampFormat,
        }
    }

    /// The same for a comma-separated list of them.
    pub(super) fn list_message(self) -> Msg {
        match self {
            Format::Date => Msg::DateFormats,
            Format::Time => Msg::TimeFormats,
            Format::DateTime => Msg::DateTimeFormats,
            Format::Timestamp => Msg::TimestampFormats,
        }
    }

    /// What serde says it expected of a value that is no text (`invalid
    /// type: integer `3`, expected …`).
    pub(super) fn expected(self) -> &'static str {
        match self {
            Format::Date => "a date as YYYY-MM-DD",
            Format::Time => "a time as HH:MM or HH:MM:SS",
            Format::DateTime => "a date and time without an offset, as YYYY-MM-DDTHH:MM:SS",
            Format::Timestamp => "a moment with its offset, as YYYY-MM-DDTHH:MM:SSZ or …+01:00",
        }
    }

    /// Has `text` the format?
    pub(super) fn fits(self, text: &str) -> bool {
        let rest = match self {
            Format::Date => after_day(text),
            Format::Time => after_time(text),
            Format::DateTime => after_date_time(text),
            Format::Timestamp => after_date_time(text).and_then(after_offset),
        };
        rest == Some("")
    }
}

/// What follows `shape` at the start of `text`: a `0` is any digit, the
/// rest itself.
fn after<'a>(text: &'a str, shape: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(shape.len())?;
    let fits = |(byte, shape): (u8, u8)| match shape {
        b'0' => byte.is_ascii_digit(),
        _ => byte == shape,
    };
    start.bytes().zip(shape.bytes()).all(fits).then_some(rest)
}

/// What follows `YYYY-MM-DD`.
fn after_day(text: &str) -> Option<&str> {
    after(text, "0000-00-00")
}

/// What follows `YYYY-MM-DD`, `T` or a space, and a time.
fn after_date_time(text: &str) -> Option<&str> {
    let rest = after_day(text)?;
    after_time(rest.strip_prefix(['T', ' '])?)
}

/// What follows `HH:MM`, `HH:MM:SS` or `HH:MM:SS.fraction`.
fn after_time(text: &str) -> Option<&str> {
    let rest = after_hour(text)?;
    let Some(after_seconds) = after(rest, ":00") else {
        return Some(rest);
    };
    // jiff reads a leap second, `:60`, as `:59`.
    if rest[1..].starts_with('6') {
        return None;
    }
    match after_seconds.strip_prefix('.') {
        Some(fraction) => {
            let rest = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
            (1..=9)
                .contains(&(fraction.len() - rest.len()))
                .then_some(rest)
        }
        None => Some(after_seconds),
    }
}

/// What follows `HH:MM`, up to `23:59`.
fn after_hour(text: &str) -> Option<&str> {
    let rest = after(text, "00:00")?;
    (&text[..2] <= "23" && &text[3..5] <= "59").then_some(rest)
}

/// What follows `Z` or `±HH:MM`.
fn after_offset(text: &str) -> Option<&str> {
    match text.strip_prefix('Z') {
        Some(rest) => Some(rest),
        None => after_hour(text.strip_prefix(['+', '-'])?),
    }
}
