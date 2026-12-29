//! Statements written by hand, their types said: what the query layer
//! does not say (a window function), checked against the database by
//! `zeste dbcheck` (`app()` lists them: `.statements(statements())`).

use zeste::db::{Checked, Statement};

/// Each journey of a train, with its booked seats and its rank among the
/// train's journeys by them (a window function).
// ANCHOR: statement
pub static BOOKED_BY_JOURNEY: Statement<(i64,), (String, i64, i64)> = Statement::new(
    "booked_by_journey",
    "SELECT j.code, count(r.id), rank() OVER (ORDER BY count(r.id) DESC) \
     FROM timetable_journey j \
     LEFT JOIN booking_reservation r ON r.journey_id = j.id AND r.status = 'booked' \
     WHERE j.train_id = $1 \
     GROUP BY j.code ORDER BY j.code",
);
// ANCHOR_END: statement

/// The domain's statements, for the checks.
pub fn statements() -> Vec<&'static dyn Checked> {
    vec![&BOOKED_BY_JOURNEY]
}
