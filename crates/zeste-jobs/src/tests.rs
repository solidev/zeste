use super::schedule::due;
use super::*;
use jiff::Timestamp;
use jiff::civil::{DateTime, date};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Serialize, Deserialize)]
struct Unit;
impl Job for Unit {
    const NAME: &'static str = "test.unit";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Defaults {
    #[serde(default)]
    limit: i64,
}
impl Job for Defaults {
    const NAME: &'static str = "test.defaults";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Needs {
    id: i64,
}
impl Job for Needs {
    const NAME: &'static str = "test.needs";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

#[test]
fn arguments_given_none() {
    let jobs = Jobs::new().job::<Unit>().job::<Defaults>().job::<Needs>();
    assert_eq!(jobs.arguments("test.unit", None), Ok(Value::Null));
    assert_eq!(jobs.arguments("test.defaults", None), Ok(json!({})));
    assert!(
        jobs.arguments("test.needs", None)
            .unwrap_err()
            .contains("needs arguments")
    );
    let given = r#"{"id": 3}"#.to_owned();
    assert_eq!(
        jobs.arguments("test.needs", Some(&given)),
        Ok(json!({"id": 3}))
    );
    assert!(
        jobs.arguments("nope", None)
            .unwrap_err()
            .contains("no such job")
    );
}

/// `at`, a time of UTC.
fn utc_at(at: DateTime) -> Timestamp {
    TimeZone::UTC.to_timestamp(at).unwrap()
}

#[test]
fn what_is_due() {
    let cron: croner::Cron = "0 2 * * *".parse().unwrap();
    let paris = &jiff::tz::get!("Europe/Paris");
    let utc = |y, m, d, h, mi| utc_at(date(y, m, d).at(h, mi, 0, 0));
    let window = jiff::SignedDuration::from_mins(2);
    // 02:00 in Paris is 01:00 UTC in winter, 00:00 in summer.
    assert_eq!(
        due(
            &cron,
            paris,
            utc(2026, 1, 9, 12, 0),
            utc(2026, 1, 10, 1, 1),
            true,
            window
        ),
        Some(utc(2026, 1, 10, 1, 0))
    );
    assert_eq!(
        due(
            &cron,
            paris,
            utc(2026, 7, 9, 12, 0),
            utc(2026, 7, 10, 0, 1),
            true,
            window
        ),
        Some(utc(2026, 7, 10, 0, 0))
    );
    // Nothing due yet.
    assert_eq!(
        due(
            &cron,
            paris,
            utc(2026, 1, 10, 1, 0),
            utc(2026, 1, 10, 12, 0),
            true,
            window
        ),
        None
    );
    // Missed for three days: queued once, the latest; or skipped.
    assert_eq!(
        due(
            &cron,
            paris,
            utc(2026, 1, 1, 12, 0),
            utc(2026, 1, 4, 12, 0),
            true,
            window
        ),
        Some(utc(2026, 1, 4, 1, 0))
    );
    assert_eq!(
        due(
            &cron,
            paris,
            utc(2026, 1, 1, 12, 0),
            utc(2026, 1, 4, 12, 0),
            false,
            window
        ),
        None
    );
    // The night of the change to summer time: 02:00 does not exist in
    // Paris on 2026-03-29; the run is not lost.
    let at = due(
        &cron,
        paris,
        utc(2026, 3, 28, 12, 0),
        utc(2026, 3, 29, 12, 0),
        true,
        window,
    )
    .unwrap();
    assert_eq!(TimeZone::UTC.to_datetime(at).date(), date(2026, 3, 29));
}

#[test]
fn a_schedule_never_run_counts_from_the_first_call() {
    // Every minute; the worker starts at 10:00:30 and schedules every 20 s.
    // A schedule that never queued a run counts from that first call: the
    // call of 10:01:10 queues 10:01. Counted from one second before each
    // call, it never would, unless a call fell in the minute's first second.
    let cron: croner::Cron = "* * * * *".parse().unwrap();
    let at = |h, mi, s| utc_at(date(2026, 1, 10).at(h, mi, s, 0));
    let window = jiff::SignedDuration::from_mins(2);
    let since = at(10, 0, 30);
    let due_at = |now| due(&cron, &TimeZone::UTC, since, now, true, window);
    assert_eq!(due_at(at(10, 0, 30)), None);
    assert_eq!(due_at(at(10, 0, 50)), None);
    assert_eq!(due_at(at(10, 1, 10)), Some(at(10, 1, 0)));
    let now = at(10, 1, 10);
    assert_eq!(
        due(
            &cron,
            &TimeZone::UTC,
            now - jiff::SignedDuration::from_secs(1),
            now,
            true,
            window
        ),
        None
    );
}

#[test]
fn a_domains_jobs_are_included() {
    // A domain gives its jobs and schedules; the application includes
    // them, and keeps the settings of the whole plugin.
    let billing = Jobs::new().job::<Needs>().every("0 2 * * *", Unit).unwrap();
    let timetable = Jobs::new().job::<Defaults>().job::<Unit>();
    let jobs = Jobs::new()
        .timezone("Europe/Paris")
        .unwrap()
        .include(billing)
        .include(timetable);
    let mut names: Vec<_> = jobs.inner.jobs.keys().copied().collect();
    names.sort_unstable();
    assert_eq!(names, ["test.defaults", "test.needs", "test.unit"]);
    assert_eq!(jobs.inner.schedules.len(), 1);
    assert_eq!(jobs.inner.schedules[0].job, "test.unit");
    assert_eq!(jobs.inner.timezone.iana_name(), Some("Europe/Paris"));
}

#[test]
fn a_time_zone_by_its_name() {
    // A name of before 1993, in few machines' files: zeste has it.
    for name in ["Europe/Paris", "UTC", "US/Eastern"] {
        assert!(Jobs::new().timezone(name).is_ok(), "{name}");
    }
    let refused = Jobs::new().timezone("Europe/Pari").err();
    assert_eq!(refused.unwrap(), "Europe/Pari: not a time zone");
}

#[test]
#[should_panic(expected = "a setting of the whole plugin")]
fn a_domain_does_not_set_the_time_zone() {
    let part = Jobs::new().job::<Unit>().timezone("UTC").unwrap();
    let _ = Jobs::new().include(part);
}

#[derive(Serialize, Deserialize)]
struct SameName;
impl Job for SameName {
    const NAME: &'static str = "test.unit";
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

#[test]
#[should_panic(expected = "two jobs are named `test.unit`")]
fn two_jobs_of_one_name_are_refused() {
    let _ = Jobs::new()
        .job::<Unit>()
        .include(Jobs::new().job::<SameName>());
}

#[test]
fn canonical_json_sorts_the_keys() {
    let a = json!({"b": 1, "a": {"d": [1, {"y": 2, "x": 1}], "c": null}});
    let b = json!({"a": {"c": null, "d": [1, {"x": 1, "y": 2}]}, "b": 1});
    assert_eq!(keys::canonical(&a), keys::canonical(&b));
    assert_eq!(
        keys::canonical(&b),
        r#"{"a":{"c":null,"d":[1,{"x":1,"y":2}]},"b":1}"#
    );
}

#[derive(Serialize, Deserialize)]
struct Alone;
impl Job for Alone {
    const NAME: &'static str = "test.alone";
    const EXCLUSIVE: bool = true;
    async fn run(self, _: &JobCtx) -> Result<(), JobError> {
        Ok(())
    }
}

#[test]
fn the_keys_of_a_run() {
    // EXCLUSIVE: a limit of 1 on the job's name; no dedupe.
    let alone = keys::keys_of::<Alone>(&Value::Null);
    assert_eq!(alone.limit, Some(("test.alone".to_owned(), 1)));
    assert_eq!(alone.dedupe, None);
    assert_eq!(Limit::new("k", 0).max, 1);
    // Neither, by default, and the job's TIMEOUT; arguments that are not
    // the job's: none.
    let unit = keys::keys_of::<Unit>(&Value::Null);
    assert_eq!((unit.dedupe, unit.limit), (None, None));
    assert_eq!(unit.timeout, Some(Unit::TIMEOUT));
    assert_eq!(
        keys::keys_of::<Needs>(&json!({"nope": 1})),
        keys::Keys::default()
    );
    // A schedule's: its job and arguments, the job's limit kept.
    let scheduled = keys::scheduled_keys(alone, "test.alone", &Value::Null);
    assert_eq!(
        scheduled.dedupe,
        Some(("test.alone:schedule:".to_owned(), Some("null".to_owned())))
    );
    assert_eq!(scheduled.limit, Some(("test.alone".to_owned(), 1)));
}
