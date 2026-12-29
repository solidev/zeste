//! An interval's text and its parts.

use super::Interval;

#[test]
fn written_as_iso_8601() {
    let cases = [
        (
            Interval::days(1).0 + Interval::hours(2).0 + Interval::minutes(30).0,
            "P1DT2H30M",
        ),
        (Interval::minutes(-5).0, "-PT5M"),
        (Interval::microseconds(1_500_000).0, "PT1.5S"),
        (Interval::microseconds(250).0, "PT0.00025S"),
        (Interval::default().0, "PT0S"),
        (Interval::days(3).0, "P3D"),
        (Interval::seconds(3600).0, "PT1H"),
    ];
    for (delta, text) in cases {
        assert_eq!(Interval(delta).to_string(), text);
        assert_eq!(text.parse::<Interval>(), Ok(Interval(delta)), "{text}");
    }
}

#[test]
fn read_from_the_three_forms() {
    let two_and_a_half = Interval::days(1).0 + Interval::minutes(150).0;
    for text in [
        "P1DT2H30M",
        "P1DT02H30M00S",
        "PT26H30M",
        "P1DT2.5H",
        "1 02:30:00",
        "1 day 02:30:00",
        "1 day, 2:30:00",
        "+1 days 02:30:00.000",
    ] {
        assert_eq!(
            text.parse::<Interval>(),
            Ok(Interval(two_and_a_half)),
            "{text}"
        );
    }
    assert_eq!("-00:05:00".parse(), Ok(Interval::minutes(-5)));
    assert_eq!("-1 days +23:55:00".parse(), Ok(Interval::minutes(-5)));
    assert_eq!("05:00".parse(), Ok(Interval::minutes(5)));
    assert_eq!("300".parse(), Ok(Interval::minutes(5)));
    assert_eq!("P1W".parse(), Ok(Interval::days(7)));
    assert_eq!("P1M".parse(), Ok(Interval::days(30)));
    assert_eq!("2 days".parse(), Ok(Interval::days(2)));
    assert_eq!("00:00:00.25".parse(), Ok(Interval::microseconds(250_000)));
    for wrong in ["", "P", "PT", "P1H", "1:2:3:4", "soon", "P1DT", "12:x:00"] {
        assert!(wrong.parse::<Interval>().is_err(), "{wrong}");
    }
}

#[test]
fn a_month_is_thirty_days() {
    assert_eq!(
        Interval::from_parts(1, 2, 3),
        Interval::microseconds(32 * 86_400_000_000 + 3)
    );
    assert_eq!(
        Interval::from_parts(0, -1, 3_600_000_000),
        Interval::hours(-23)
    );
    assert_eq!(
        Interval::hours(-25).days_and_microseconds(),
        (-1, -3_600_000_000)
    );
}

#[test]
fn serde_writes_iso_and_reads_django() {
    let json = serde_json::to_string(&Interval::minutes(90)).unwrap();
    assert_eq!(json, "\"PT1H30M\"");
    let read: Interval = serde_json::from_str("\"01:30:00\"").unwrap();
    assert_eq!(read, Interval::minutes(90));
}
