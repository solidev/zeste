//! An interval as text: written as ISO 8601 (`P1DT2H30M`), read from ISO
//! 8601, Django's form (`1 02:30:00`, `-00:05:00`, `300`) and
//! PostgreSQL's (`1 day 02:30:00`, `-1 days +02:00:00`).

use std::str::FromStr;

use super::{DAY, Interval};

/// Microseconds in a second, a minute, an hour.
const SECOND: i64 = 1_000_000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;

/// ISO 8601, its zero parts left out: `P1DT2H30M`, `-PT5M`,
/// `PT1.5S`, `PT0S`.
pub(super) fn iso(interval: Interval) -> String {
    let micros = interval.as_microseconds();
    let sign = if micros < 0 { "-" } else { "" };
    let mut rest = micros.unsigned_abs();
    let unsigned = |unit: i64| unit.unsigned_abs();
    let days = rest / unsigned(DAY);
    rest %= unsigned(DAY);
    let hours = rest / unsigned(HOUR);
    rest %= unsigned(HOUR);
    let minutes = rest / unsigned(MINUTE);
    rest %= unsigned(MINUTE);
    let (seconds, fraction) = (rest / unsigned(SECOND), rest % unsigned(SECOND));
    let mut out = format!("{sign}P");
    if days > 0 {
        out.push_str(&format!("{days}D"));
    }
    let mut time = String::new();
    if hours > 0 {
        time.push_str(&format!("{hours}H"));
    }
    if minutes > 0 {
        time.push_str(&format!("{minutes}M"));
    }
    if fraction > 0 {
        let digits = format!("{fraction:06}");
        time.push_str(&format!("{seconds}.{}S", digits.trim_end_matches('0')));
    } else if seconds > 0 || (days == 0 && time.is_empty()) {
        time.push_str(&format!("{seconds}S"));
    }
    if !time.is_empty() {
        out.push('T');
        out.push_str(&time);
    }
    out
}

/// What a text that is no interval is told.
fn invalid(text: &str) -> String {
    format!("`{text}` is not a duration (ISO 8601 `P1DT2H30M`, or `1 02:30:00`)")
}

/// `12.5` as microseconds of `unit`.
fn decimal(number: &str, unit: i64) -> Option<i64> {
    let (whole, fraction) = number.split_once(['.', ',']).unwrap_or((number, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let mut micros = whole.checked_mul(unit)?;
    if !fraction.is_empty() {
        let digits: String = fraction.chars().take(9).collect();
        let parsed: i64 = digits.parse().ok()?;
        let scale = 10i64.checked_pow(u32::try_from(digits.len()).ok()?)?;
        micros = micros.checked_add(parsed.checked_mul(unit)? / scale)?;
    }
    Some(micros)
}

/// ISO 8601: `P[nY][nM][nW][nD][T[nH][nM][nS]]`, a year 365 days, a
/// month 30.
fn parse_iso(body: &str) -> Option<i64> {
    let (date, time) = body.split_once('T').unwrap_or((body, ""));
    if date.is_empty() && time.is_empty() {
        return None;
    }
    let date_units = [
        ('Y', 365 * DAY),
        ('M', 30 * DAY),
        ('W', 7 * DAY),
        ('D', DAY),
    ];
    let time_units = [('H', HOUR), ('M', MINUTE), ('S', SECOND)];
    let a = designated(date, &date_units)?;
    let b = designated(time, &time_units)?;
    if body.ends_with('T') {
        return None;
    }
    a.checked_add(b)
}

/// `1D2H…`, each number followed by one of `units`, in their order.
fn designated(text: &str, units: &[(char, i64)]) -> Option<i64> {
    let mut total = 0i64;
    let mut number = String::new();
    let mut next = 0;
    for c in text.chars() {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            number.push(c);
            continue;
        }
        let at = units[next..].iter().position(|(u, _)| *u == c)? + next;
        total = total.checked_add(decimal(&number, units[at].1)?)?;
        number.clear();
        next = at + 1;
    }
    number.is_empty().then_some(total)
}

/// `[-]HH:MM:SS[.f]`, `MM:SS`, `SS`: Django's and PostgreSQL's time.
fn clock(text: &str) -> Option<i64> {
    let (negative, text) = match text.strip_prefix(['-', '+']) {
        Some(rest) => (text.starts_with('-'), rest),
        None => (false, text),
    };
    let parts: Vec<&str> = text.split(':').collect();
    let units: &[i64] = match parts.len() {
        1 => &[SECOND],
        2 => &[MINUTE, SECOND],
        3 => &[HOUR, MINUTE, SECOND],
        _ => return None,
    };
    let mut total = 0i64;
    for (at, (part, unit)) in parts.iter().zip(units).enumerate() {
        let last = at + 1 == parts.len();
        if part.is_empty() || (!last && !part.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        total = total.checked_add(decimal(part, *unit)?)?;
    }
    Some(if negative { -total } else { total })
}

/// `[n day[s][,]] [clock]`: Django's `1 02:30:00` and PostgreSQL's
/// `1 day 02:30:00`, `-1 days +02:00:00`.
fn parse_clock(text: &str) -> Option<i64> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (days, rest) = match words.as_slice() {
        [one] => (0, *one),
        [days, word, rest @ ..] if word.trim_end_matches(',').starts_with("day") => {
            let days = days.parse::<i64>().ok()?;
            match rest {
                [] => return days.checked_mul(DAY),
                [time] => (days, *time),
                _ => return None,
            }
        }
        [days, rest] => (days.parse::<i64>().ok()?, *rest),
        _ => return None,
    };
    days.checked_mul(DAY)?.checked_add(clock(rest)?)
}

impl FromStr for Interval {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let trimmed = text.trim();
        let (negative, body) = match trimmed.strip_prefix('-') {
            Some(rest) if rest.starts_with('P') => (true, rest),
            _ => (false, trimmed),
        };
        let micros = match body.strip_prefix('P') {
            Some(iso) => parse_iso(iso).map(|m| if negative { -m } else { m }),
            None => parse_clock(trimmed),
        };
        micros
            .map(Interval::microseconds)
            .ok_or_else(|| invalid(text))
    }
}
