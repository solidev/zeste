//! Statements written by hand (`zeste::db::Statement`): run with their
//! types, prepared against the database as `zeste dbcheck` does (their
//! parameters and columns compared with the types), and what `zeste check`
//! says without a database.

use zeste::db::{Checked, Statement};
use zeste::testing::Test;

#[zeste::test(seed = "../seed.sql")]
async fn a_statement_runs_and_is_checked(t: Test) {
    let rows =
        t.db.fetch(&booking_ops::BOOKED_BY_JOURNEY, (1,))
            .await
            .unwrap();
    assert!(!rows.is_empty(), "{rows:?}");
    // Each journey once, ranked.
    assert!(rows.iter().all(|(_, _, rank)| *rank >= 1), "{rows:?}");
    // As dbcheck prepares it: nothing to say.
    for statement in sample::app().checked_statements() {
        let (params, columns) = t.db.prepare_types(statement.sql()).await.unwrap();
        assert_eq!(
            statement.prepared(&params, &columns),
            Vec::<String>::new(),
            "{}",
            statement.name()
        );
    }
    // Wrong types: said, each.
    static WRONG: Statement<(String,), (i32, i64)> = Statement::new(
        "wrong",
        "SELECT j.code, count(*) FROM timetable_journey j WHERE j.train_id = $1 GROUP BY j.code",
    );
    let (params, columns) = t.db.prepare_types(WRONG.sql()).await.unwrap();
    let said = WRONG.prepared(&params, &columns);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].contains(
            "parameter $1: `alloc::string::String` is not read from or written as a `int8`"
        ),
        "{said:?}"
    );
    assert!(
        said[1].contains("column `code`: `i32` is not read from or written as a `varchar`"),
        "{said:?}"
    );
    // SQL the database refuses: prepared, refused.
    assert!(
        t.db.prepare_types("SELECT nothing FROM nowhere")
            .await
            .is_err()
    );
}

#[test]
fn check_says_a_parameter_without_its_placeholder() {
    static SHORT: Statement<(i64, i64), (i64,)> = Statement::new("short", "SELECT $1::int8");
    assert_eq!(
        SHORT.problems(),
        ["the statement `short` uses $1 at most, and says 2 parameters"]
    );
    let app = sample::app().statements(vec![&SHORT]);
    assert!(app.plugin_problems().iter().any(|p| p.contains("`short`")));
}
