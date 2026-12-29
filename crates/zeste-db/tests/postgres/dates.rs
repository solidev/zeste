//! The four column types of dates and times, through PostgreSQL and back.

use zeste_db::jiff::Timestamp;
use zeste_db::jiff::civil::{Date, DateTime, Time, date};
use zeste_query::Value;

use super::*;

/// What a row of the four types reads as.
type Moments = (Timestamp, DateTime, Date, Time);

/// The four values sent as parameters, read back with the texts PostgreSQL
/// gives of them.
async fn round_trip(db: &Db, values: Moments) -> (Moments, String) {
    let (at, local, day, time) = values;
    let rows: Vec<(Timestamp, DateTime, Date, Time, String)> = db
        .query_sql(
            "SELECT a, l, d, t, concat_ws(' | ', a AT TIME ZONE 'UTC', l, d, t) \
             FROM (SELECT $1::timestamptz a, $2::timestamp l, $3::date d, $4::time t) x",
            &[
                Value::from(at),
                Value::from(local),
                Value::from(day),
                Value::from(time),
            ],
        )
        .await
        .unwrap();
    let (at, local, day, time, text) = rows.into_iter().next().unwrap();
    ((at, local, day, time), text)
}

#[tokio::test]
async fn dates_and_times_come_back_as_sent() {
    let Some(db) = db("zeste_db_dates").await else {
        return;
    };
    let cases = [
        // Microseconds kept.
        (
            "2026-12-28T10:11:12.123456",
            "2026-12-28 10:11:12.123456 | 2026-12-28 10:11:12.123456 | 2026-12-28 | 10:11:12.123456",
        ),
        // Before 1970 and before 2000, PostgreSQL's own zero.
        (
            "1969-12-31T23:59:59.999999",
            "1969-12-31 23:59:59.999999 | 1969-12-31 23:59:59.999999 | 1969-12-31 | 23:59:59.999999",
        ),
        // Before 1 CE: jiff's year -43 is 44 BC.
        (
            "-000043-03-15T00:00:00.000001",
            "0044-03-15 00:00:00.000001 BC | 0044-03-15 00:00:00.000001 BC | 0044-03-15 BC | 00:00:00.000001",
        ),
    ];
    for (local, text) in cases {
        let local: DateTime = local.parse().unwrap();
        let at = zeste_db::jiff::tz::TimeZone::UTC
            .to_timestamp(local)
            .unwrap();
        let sent = (at, local, local.date(), local.time());
        assert_eq!(round_trip(&db, sent).await, (sent, text.to_owned()));
    }
    // PostgreSQL holds microseconds: what is finer is dropped.
    let fine: DateTime = "2026-12-28T10:11:12.123456789".parse().unwrap();
    let at = Timestamp::UNIX_EPOCH;
    let ((_, read, _, time), _) = round_trip(&db, (at, fine, fine.date(), fine.time())).await;
    assert_eq!(read.to_string(), "2026-12-28T10:11:12.123456");
    assert_eq!(time.to_string(), "10:11:12.123456");
}

/// What jiff's types cannot hold is an error when it is read, not another
/// date: PostgreSQL's infinities, a moment past 9999-12-30T22:00Z (jiff's
/// last), the time `24:00`.
#[tokio::test]
async fn what_no_type_holds_is_refused() {
    async fn read<T>(db: &Db, sql: &str) -> Result<(), String>
    where
        T: for<'a> zeste_db::FromSql<'a> + Send,
        (T,): FromRow,
    {
        let rows: Result<Vec<(T,)>, _> = db.query_sql(&format!("SELECT {sql}"), &[]).await;
        rows.map(drop).map_err(|e| e.to_string())
    }
    let Some(db) = db("zeste_db_dates_refused").await else {
        return;
    };
    for sign in ["", "-"] {
        let infinite = |ty: &str| format!("'{sign}infinity'::{ty}");
        for refused in [
            read::<Timestamp>(&db, &infinite("timestamptz")).await,
            read::<DateTime>(&db, &infinite("timestamp")).await,
            read::<Date>(&db, &infinite("date")).await,
        ] {
            assert!(refused.unwrap_err().contains("value too large to decode"));
        }
    }
    let last = "'9999-12-30 22:00:00Z'::timestamptz";
    assert_eq!(read::<Timestamp>(&db, last).await, Ok(()));
    let past = "'9999-12-31 23:59:59Z'::timestamptz";
    assert!(read::<Timestamp>(&db, past).await.is_err());
    assert!(read::<Time>(&db, "'24:00'::time").await.is_err());
    // A column of no time zone goes to the end of the year.
    let local = "'9999-12-31 23:59:59'::timestamp";
    assert_eq!(read::<DateTime>(&db, local).await, Ok(()));
    assert_eq!(date(9999, 12, 31), Date::MAX);
}
