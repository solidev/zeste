//! A date or a time as a spreadsheet counts it: the days since 1899-12-31,
//! the time a fraction of a day (rust_xlsxwriter's own conversions are for
//! other versions of jiff).

use jiff::civil::{Date, DateTime, Time, date};
use rust_xlsxwriter::IntoExcelDateTime;

/// A number of days, written in a cell of a date's format.
pub(super) struct Serial(f64);

impl IntoExcelDateTime for Serial {
    fn to_excel_serial_date(&self) -> f64 {
        self.0
    }
}

impl From<Date> for Serial {
    fn from(day: Date) -> Self {
        let days = day.duration_since(date(1899, 12, 31)).as_hours() / 24;
        // Excel has a 29 February 1900: the days after it count one more.
        let after_it = i64::from(days > 59);
        Serial((days + after_it) as f64)
    }
}

/// To the millisecond, as Excel holds it.
impl From<Time> for Serial {
    fn from(time: Time) -> Self {
        let millis = time.duration_since(Time::midnight()).as_millis();
        Serial(millis as f64 / 86_400_000.0)
    }
}

impl From<DateTime> for Serial {
    fn from(at: DateTime) -> Self {
        Serial(Serial::from(at.date()).0 + Serial::from(at.time()).0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_as_excel_counts_them() {
        let days = |d: Date| Serial::from(d).0;
        assert_eq!(days(date(1900, 1, 1)), 1.0);
        assert_eq!(days(date(1900, 2, 28)), 59.0);
        assert_eq!(days(date(1900, 3, 1)), 61.0);
        assert_eq!(days(date(2026, 12, 28)), 46_384.0);
        // Before Excel's first day: a negative number.
        assert_eq!(days(date(1865, 4, 25)), -12_668.0);
        let noon = Serial::from(date(2026, 12, 28).at(12, 0, 0, 1_999_999)).0;
        assert_eq!(noon, 46_384.0 + 43_200_001.0 / 86_400_000.0);
    }
}
