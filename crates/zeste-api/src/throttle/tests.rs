use super::throttling::judged;
use super::*;

#[test]
fn rates_read_as_drf_writes_them() {
    assert_eq!(Rate::parse("100/hour"), Ok(Rate::per_hour(100)));
    assert_eq!(Rate::parse("5/minute"), Ok(Rate::per_minute(5)));
    assert_eq!(Rate::parse("5/10minutes"), Ok(Rate::new(5, 600)));
    assert_eq!(Rate::parse("1/day"), Ok(Rate::per_day(1)));
    assert_eq!(Rate::parse("3/s"), Ok(Rate::per_second(3)));
    assert!(Rate::parse("100/hr").is_err());
    assert!(Rate::parse("0/hour").is_err());
    assert!(Rate::parse("hour").is_err());
    assert_eq!(Rate::new(5, 600).to_string(), "5/10minutes");
    assert_eq!(Rate::per_hour(100).to_string(), "100/hour");
}

#[test]
fn the_sliding_window_weighs_the_previous_one() {
    let rate = Rate::per_minute(10);
    // Half the window gone: half of the previous one counts.
    assert!(!judged(rate, 10, 5, 30.0).refused());
    assert!(judged(rate, 10, 6, 30.0).refused());
    // The previous window gone by: the current alone.
    assert!(!judged(rate, 0, 10, 59.0).refused());
    assert!(judged(rate, 0, 11, 1.0).refused());
}

#[test]
fn retry_after_says_when_one_more_fits() {
    let rate = Rate::per_minute(10);
    // 10 in this window, nothing before, 20 s in: the next window,
    // once a tenth of this one has slid out (40 s + 6 s).
    let verdict = judged(rate, 0, 11, 20.0);
    assert_eq!(verdict.retry_after, Some(46));
    // 10 before, 5 now, 30 s in (10 × 0.5 + 5 = 10): one more when the
    // previous one weighs 4, at 36 s.
    let verdict = judged(rate, 10, 6, 30.0);
    assert_eq!(verdict.retry_after, Some(6));
    assert_eq!(
        verdict.answer().header("retry-after"),
        Some("6"),
        "the header"
    );
}
