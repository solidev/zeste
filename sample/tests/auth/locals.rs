//! The request's user told to the database (`Application::locals`): an
//! audit trigger on the users' table names who wrote, at the sign-in (its
//! `last_login`), in a request signed in, and nobody in an anonymous one.

use super::*;
use zeste::prelude::*;

const AUDIT: &str = "
    CREATE TABLE test_audit (id bigserial PRIMARY KEY, user_id bigint, op text);
    CREATE FUNCTION test_audit() RETURNS trigger LANGUAGE plpgsql AS $$
    BEGIN
        INSERT INTO test_audit (user_id, op)
        VALUES (nullif(current_setting('app.user_id', true), '')::bigint, left(TG_OP, 1));
        RETURN NULL;
    END $$;
    CREATE TRIGGER t_audit AFTER UPDATE ON accounts_user
        FOR EACH ROW EXECUTE FUNCTION test_audit();";

async fn audit(db: &Db) -> Vec<(Option<i64>,)> {
    db.query_sql("SELECT user_id FROM test_audit ORDER BY id", &[])
        .await
        .unwrap()
}

#[zeste::test(schema, seed = "../../seed.sql")]
async fn the_trigger_knows_who_writes(t: Test) {
    let db = t.db.clone();
    passwords(&db).await;
    db.batch_execute(AUDIT).await.unwrap();
    let app = app(&Memory::new(), auth()).locals_user_id();
    assert!(
        app.plugin_problems().is_empty(),
        "{:?}",
        app.plugin_problems()
    );
    let state = app.state(db.clone());

    // The sign-in writes alice's `last_login`, as alice (3).
    let body = json!({ "username": "alice", "password": "alice-password" });
    let (status, pair) = call(&app, &state, "POST", "/auth/token", None, body, None).await;
    assert_eq!(status, 200, "{pair}");
    let bearer = format!("Bearer {}", pair["access"].as_str().unwrap());

    // A request signed in, then an anonymous one, write the same row.
    let rename = |name: &'static str| {
        Update::<User>::new()
            .set(User::email(), Some(name.to_owned()))
            .filter(User::username().eq("alice"))
    };
    let ctx = state.ctx(Some(&bearer)).await.unwrap();
    ctx.db.execute(&rename("a@example.org")).await.unwrap();
    let anonymous = state.ctx(None).await.unwrap();
    anonymous
        .db
        .execute(&rename("b@example.org"))
        .await
        .unwrap();
    assert_eq!(audit(&db).await, [(Some(3),), (Some(3),), (None,)]);
}

#[test]
fn check_refuses_a_name_without_a_dot_and_one_set_for_some() {
    let app = app(&Memory::new(), auth()).locals(|who| {
        let locals = zeste::db::Locals::new().set("user_id", who.map(|u| u.id));
        match who {
            Some(_) => locals.set("app.staff", true),
            None => locals,
        }
    });
    let problems = app.plugin_problems();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].contains("`app.staff` is set for a signed-in user"),
        "{problems:?}"
    );
    assert!(
        problems[1].contains("`user_id`: a setting of the application's has a dot"),
        "{problems:?}"
    );
}
