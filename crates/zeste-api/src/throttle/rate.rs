//! A [`Rate`]: a number of requests in a window, read as DRF writes it
//! (`100/hour`, `5/10minutes`: [`Rate::parse`]) and written back the same
//! way; [`IntoRate`], what a builder takes (a `Rate` or its text, a wrong
//! one kept to be said by `zeste check`).

use std::fmt;
use std::time::Duration;

use super::Rate;

impl Rate {
    /// `count` requests every `seconds` (each at least 1).
    pub const fn new(count: u32, seconds: u32) -> Rate {
        Rate {
            count: if count == 0 { 1 } else { count },
            seconds: if seconds == 0 { 1 } else { seconds },
        }
    }

    /// `count` requests a second.
    pub const fn per_second(count: u32) -> Rate {
        Rate::new(count, 1)
    }

    /// `count` requests a minute.
    pub const fn per_minute(count: u32) -> Rate {
        Rate::new(count, 60)
    }

    /// `count` requests an hour.
    pub const fn per_hour(count: u32) -> Rate {
        Rate::new(count, 3600)
    }

    /// `count` requests a day.
    pub const fn per_day(count: u32) -> Rate {
        Rate::new(count, 86_400)
    }

    /// A rate as DRF writes it: `N/second`, `N/minute`, `N/hour`, `N/day`
    /// (or their plurals), or a number of them, `N/10minutes`. What
    /// `#[resource(throttle(..))]` reads when the code compiles.
    pub fn parse(text: &str) -> Result<Rate, String> {
        let (count, seconds) = parse_rate(text)?;
        Ok(Rate::new(count, seconds))
    }

    /// The requests allowed in a window.
    pub fn count(self) -> u32 {
        self.count
    }

    /// The window's length.
    pub fn window(self) -> Duration {
        Duration::from_secs(u64::from(self.seconds))
    }
}

impl fmt::Display for Rate {
    /// As it is written: `100/hour`, `5/10minutes`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (unit, length) = [
            (86_400, "day"),
            (3600, "hour"),
            (60, "minute"),
            (1, "second"),
        ]
        .into_iter()
        .find(|(length, _)| self.seconds.is_multiple_of(*length))
        .map(|(length, unit)| (unit, self.seconds / length))
        .unwrap_or(("second", self.seconds));
        match length {
            1 => write!(f, "{}/{unit}", self.count),
            n => write!(f, "{}/{n}{unit}s", self.count),
        }
    }
}

/// What a rate that does not read says: the same words when the code
/// compiles (`#[resource(throttle(..))]`) and when the application
/// starts ([`Throttle`](super::Throttle), `ZESTE_THROTTLE_ANON`).
pub fn parse_rate(text: &str) -> Result<(u32, u32), String> {
    let refused = || {
        format!(
            "`{text}` is not a rate: write a number of requests per second, minute, hour or \
             day (`100/hour`), or per a number of them (`5/10minutes`)"
        )
    };
    let (count, per) = text.trim().split_once('/').ok_or_else(refused)?;
    let count: u32 = count.trim().parse().map_err(|_| refused())?;
    if count == 0 {
        return Err(format!(
            "`{text}`: a rate lets at least one request through; `throttle(none)` takes an \
             operation out of throttling"
        ));
    }
    let per = per.trim();
    let digits = per.chars().take_while(char::is_ascii_digit).count();
    let (times, unit) = per.split_at(digits);
    let times: u32 = match times {
        "" => 1,
        times => times.parse().map_err(|_| refused())?,
    };
    let unit = match unit.trim() {
        "s" | "sec" | "second" | "seconds" => 1,
        "m" | "min" | "minute" | "minutes" => 60,
        "h" | "hour" | "hours" => 3600,
        "d" | "day" | "days" => 86_400,
        _ => return Err(refused()),
    };
    match times.checked_mul(unit) {
        Some(seconds) if seconds > 0 => Ok((count, seconds)),
        _ => Err(refused()),
    }
}

/// A rate given at run time: written (`"100/hour"`, read when the
/// application starts) or typed (`Rate::per_hour(100)`).
pub trait IntoRate {
    /// The rate, or why the text is not one.
    fn into_rate(self) -> Result<Rate, String>;
}

impl IntoRate for Rate {
    fn into_rate(self) -> Result<Rate, String> {
        Ok(self)
    }
}

impl IntoRate for &str {
    fn into_rate(self) -> Result<Rate, String> {
        Rate::parse(self)
    }
}

impl IntoRate for String {
    fn into_rate(self) -> Result<Rate, String> {
        Rate::parse(&self)
    }
}
