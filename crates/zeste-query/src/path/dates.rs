//! The parts of dates and moments, and their truncations: Django's
//! `__year`, `ExtractMonth`, `TruncMonth`, `TruncDate`, as methods of
//! paths and expressions (`Journey::departs_at().month().ge(6)`).
//!
//! Which type has which method is said by traits on the column's type:
//! [`DatePart`] (a date or a moment: `year()` … `trunc()`), [`TimePart`]
//! (a time of day: `hour()` …), [`Moment`] (`date()`, `time()`),
//! [`Zoned`] (`in_zone()`). A moment (`Timestamp`) is read at UTC,
//! unless `.in_zone(tz)` says where; a zone is a `jiff::tz::TimeZone`, written
//! in the SQL, never a parameter, so that the same expression selected and
//! grouped by is the same.

mod unit;

pub use unit::Unit;

use jiff::tz::TimeZone;
use jiff::{
    Timestamp,
    civil::{Date, DateTime, Time},
};

use super::{Path, Typed};
use crate::expr::Expr;

mod sealed {
    /// The date and time types of jiff only.
    pub trait Sealed {}
    impl Sealed for jiff::civil::Date {}
    impl Sealed for jiff::civil::Time {}
    impl Sealed for jiff::civil::DateTime {}
    impl Sealed for jiff::Timestamp {}
}

/// A type of dates or times, and how its parts are read: a moment at
/// UTC, the others as they are.
pub trait Temporal: sealed::Sealed {
    /// The value as a clock reads it (`x AT TIME ZONE 'UTC'` for a
    /// moment).
    fn local(value: Expr) -> Expr;
}

/// A date or a moment: it has a year, a month, a day, and truncates.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a date nor a moment: it has no year, month or day",
    label = "not a `Date`, `DateTime` or `Timestamp`",
    note = "the parts of a date are for a date or a moment; a text holding one is `.cast::<Date>()` first"
)]
pub trait DatePart: Temporal {
    /// `date_trunc` of the value, of the value's type.
    fn trunc(unit: Unit, value: Expr) -> Expr;
}

/// A time of day or a moment: it has an hour, minutes and seconds.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no time of day: no hour, minute or second",
    label = "not a `Time`, `DateTime` or `Timestamp`",
    note = "a date has no hour; a moment has one"
)]
pub trait TimePart: Temporal {}

/// A moment, with or without its zone: it has a date and a time.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a moment: it has no date and time to take",
    label = "not a `DateTime` or `Timestamp`"
)]
pub trait Moment: DatePart + TimePart {}

/// A moment at a known place in time (`timestamp with time zone`): what
/// can be read in a zone.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a moment with a time zone: `in_zone` reads a `Timestamp`",
    label = "not a `Timestamp`",
    note = "a `DateTime` is in no zone already: its parts are read as they are"
)]
pub trait Zoned: Moment {}

/// A text written in the SQL: a unit. Program text, never input.
fn quoted(text: &'static str) -> Expr {
    Expr::Quoted(text)
}

fn truncated(unit: Unit, value: Expr, zone: Option<&'static str>) -> Expr {
    let mut args = vec![quoted(unit.name()), value];
    args.extend(zone.map(quoted));
    Expr::Func("date_trunc", args)
}

impl Temporal for Date {
    fn local(value: Expr) -> Expr {
        value
    }
}
impl DatePart for Date {
    fn trunc(unit: Unit, value: Expr) -> Expr {
        Expr::Cast(Box::new(truncated(unit, value, None)), "date")
    }
}

impl Temporal for Time {
    fn local(value: Expr) -> Expr {
        value
    }
}
impl TimePart for Time {}

impl Temporal for DateTime {
    fn local(value: Expr) -> Expr {
        value
    }
}
impl DatePart for DateTime {
    fn trunc(unit: Unit, value: Expr) -> Expr {
        truncated(unit, value, None)
    }
}
impl TimePart for DateTime {}
impl Moment for DateTime {}

impl Temporal for Timestamp {
    fn local(value: Expr) -> Expr {
        in_zone(value, TimeZone::UTC)
    }
}
impl DatePart for Timestamp {
    fn trunc(unit: Unit, value: Expr) -> Expr {
        truncated(unit, value, Some("UTC"))
    }
}
impl TimePart for Timestamp {}
impl Moment for Timestamp {}
impl Zoned for Timestamp {}

/// `(value AT TIME ZONE 'zone')`.
fn in_zone(value: Expr, zone: TimeZone) -> Expr {
    Expr::Infix(Box::new(value), "AT TIME ZONE", Box::new(Expr::Zone(zone)))
}

/// `CAST(<template of the local value> AS integer)`.
fn part<T: Temporal, N>(template: &'static str, value: Expr) -> Typed<i32, N> {
    let extracted = Expr::Wrapped(template, Box::new(T::local(value)));
    Typed::new(Expr::Cast(Box::new(extracted), "integer"))
}

macro_rules! parts {
    ($bound:ident: $($name:ident => $template:literal, $doc:literal;)*) => {$(
        #[doc = concat!($doc, ": `", $template, "`, an `i32`.")]
        pub fn $name(self) -> Typed<i32, N>
        where
            T: $bound,
        {
            part::<T, N>($template, self.into_expr())
        }
    )*};
}

macro_rules! date_methods {
    ($ty:ident) => {
        impl<T, N> $ty<T, N> {
            parts!(DatePart:
                year => "EXTRACT(YEAR FROM {})", "The year (Django's `__year`, `ExtractYear`)";
                iso_year => "EXTRACT(ISOYEAR FROM {})", "The year of the ISO week (`__iso_year`)";
                quarter => "EXTRACT(QUARTER FROM {})", "The quarter, 1 to 4 (`__quarter`)";
                month => "EXTRACT(MONTH FROM {})", "The month, 1 to 12 (`__month`)";
                week => "EXTRACT(WEEK FROM {})", "The ISO week, 1 to 53 (`__week`)";
                day => "EXTRACT(DAY FROM {})", "The day of the month (`__day`)";
                week_day => "(EXTRACT(DOW FROM {}) + 1)", "The day of the week, Sunday 1 to Saturday 7 (Django's `__week_day`)";
                iso_week_day => "EXTRACT(ISODOW FROM {})", "The day of the week, Monday 1 to Sunday 7 (`__iso_week_day`)";
            );
            parts!(TimePart:
                hour => "EXTRACT(HOUR FROM {})", "The hour, 0 to 23 (`__hour`)";
                minute => "EXTRACT(MINUTE FROM {})", "The minute (`__minute`)";
                second => "FLOOR(EXTRACT(SECOND FROM {}))", "The second, its fraction dropped (`__second`)";
            );

            /// The value truncated to `unit`, of its own type: Django's
            /// `TruncMonth`… (`date_trunc('month', x, 'UTC')` on a moment,
            /// at UTC; a date stays a date).
            pub fn trunc(self, unit: Unit) -> Typed<T, N>
            where
                T: DatePart,
            {
                Typed::new(T::trunc(unit, self.into_expr()))
            }

            /// The date of a moment (at UTC for a `Timestamp`):
            /// Django's `TruncDate`, `__date`.
            pub fn date(self) -> Typed<Date, N>
            where
                T: Moment,
            {
                Typed::new(Expr::Cast(Box::new(T::local(self.into_expr())), "date"))
            }

            /// The time of day of a moment (at UTC for a `Timestamp`):
            /// Django's `TruncTime`, `__time`.
            pub fn time(self) -> Typed<Time, N>
            where
                T: Moment,
            {
                Typed::new(Expr::Cast(Box::new(T::local(self.into_expr())), "time"))
            }

            /// The moment as a clock in `zone` reads it, a
            /// `DateTime` (`x AT TIME ZONE 'Europe/Paris'`), whose
            /// parts are then that zone's: Django's `tzinfo=`.
            ///
            /// `jiff::tz::get!("Europe/Paris")` is a zone whose name is
            /// checked when the code compiles.
            pub fn in_zone(self, zone: TimeZone) -> Typed<DateTime, N>
            where
                T: Zoned,
            {
                Typed::new(in_zone(self.into_expr(), zone))
            }
        }
    };
}

date_methods!(Path);

date_methods!(Typed);

#[cfg(test)]
mod tests;
