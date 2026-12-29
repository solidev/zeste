//! [`Unit`]: what a date or a moment is truncated to (`.trunc(Unit::Month)`).

use std::fmt;
use std::str::FromStr;

/// What `.trunc(unit)` keeps of a date or a moment: Django's `TruncYear`
/// … `TruncSecond`, one method and a value. The unit is written in the
/// SQL as a literal (`date_trunc('month', …)`), never a parameter: a
/// unit chosen when the request comes (a `?grouper=month`) is a `match`
/// to a `Unit`, or [`Unit::from_str`].
///
/// A unit under a day on a `date` gives the day, as PostgreSQL does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unit {
    /// The first of January.
    Year,
    /// The first day of the quarter.
    Quarter,
    /// The first of the month.
    Month,
    /// The Monday of the ISO week.
    Week,
    /// Midnight.
    Day,
    /// The hour, minutes and seconds at zero.
    Hour,
    /// The minute, seconds at zero.
    Minute,
    /// The second, without its fraction.
    Second,
}

impl Unit {
    /// Every unit, the largest first.
    pub const ALL: [Unit; 8] = [
        Unit::Year,
        Unit::Quarter,
        Unit::Month,
        Unit::Week,
        Unit::Day,
        Unit::Hour,
        Unit::Minute,
        Unit::Second,
    ];

    /// Its name, as PostgreSQL's `date_trunc` and Django's `kind` say it
    /// (`month`).
    pub fn name(self) -> &'static str {
        match self {
            Unit::Year => "year",
            Unit::Quarter => "quarter",
            Unit::Month => "month",
            Unit::Week => "week",
            Unit::Day => "day",
            Unit::Hour => "hour",
            Unit::Minute => "minute",
            Unit::Second => "second",
        }
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A unit from its name (`"month"`): what a request's `?grouper=` holds.
impl FromStr for Unit {
    type Err = String;
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Unit::ALL
            .into_iter()
            .find(|unit| unit.name() == name)
            .ok_or_else(|| format!("`{name}` is not a unit of time (year, quarter, month, week, day, hour, minute, second)"))
    }
}
