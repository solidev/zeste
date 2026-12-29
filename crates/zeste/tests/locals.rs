//! A request's settings told to the database (`Db::with_locals`): an
//! audit trigger reads who writes, on a write outside a transaction, in
//! one, by hand, and nobody once the settings say none, a pinned test
//! connection included.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.

use zeste::db::Locals;
use zeste::prelude::*;

#[derive(Debug, Clone, Model)]
#[model(table = "locals_item")]
pub struct Item {
    pub id: i64,
    #[column(max_length = 20)]
    pub name: String,
}

/// An audit trigger: who wrote, from `app.user_id`.
const AUDIT: &str = "
    CREATE TABLE locals_audit (id bigserial PRIMARY KEY, user_id bigint, op text);
    CREATE FUNCTION locals_audit() RETURNS trigger LANGUAGE plpgsql AS $$
    BEGIN
        INSERT INTO locals_audit (user_id, op)
        VALUES (nullif(current_setting('app.user_id', true), '')::bigint, left(TG_OP, 1));
        RETURN NULL;
    END $$;
    CREATE TRIGGER t_audit AFTER INSERT OR UPDATE OR DELETE ON locals_item
        FOR EACH ROW EXECUTE FUNCTION locals_audit();";

fn user(id: Option<i64>) -> Locals {
    Locals::new().set("app.user_id", id)
}

async fn audit(db: &Db) -> Vec<(Option<i64>, String)> {
    db.query_sql("SELECT user_id, op FROM locals_audit ORDER BY id", &[])
        .await
        .unwrap()
}

async fn writes(db: &Db) {
    let alice = db.with_locals(user(Some(42)));
    // Outside a transaction: wrapped in one of its own.
    let item = alice
        .insert(&Insert::<Item>::new().value(Item::name(), "a"))
        .await
        .unwrap();
    // In a transaction.
    let tx = alice.begin().await.unwrap();
    let update = Update::<Item>::new()
        .set(Item::name(), "b")
        .filter(Item::id().eq(item.id));
    tx.db().execute(&update).await.unwrap();
    tx.commit().await.unwrap();
    // By hand.
    alice
        .execute_sql("DELETE FROM locals_item", &[])
        .await
        .unwrap();
    // Nobody, after Alice, on the same connections.
    db.with_locals(user(None))
        .insert(&Insert::<Item>::new().value(Item::name(), "c"))
        .await
        .unwrap();
}

const EXPECTED: [(Option<i64>, &str); 4] = [
    (Some(42), "I"),
    (Some(42), "U"),
    (Some(42), "D"),
    (None, "I"),
];

#[tokio::test]
async fn the_trigger_knows_who_writes() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_locals")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Item>()]))
        .await
        .unwrap();
    db.batch_execute(AUDIT).await.unwrap();
    writes(&db).await;
    let expected: Vec<(Option<i64>, String)> = EXPECTED
        .iter()
        .map(|(u, o)| (*u, (*o).to_owned()))
        .collect();
    assert_eq!(audit(&db).await, expected);
}

#[tokio::test]
async fn in_a_pinned_test_connection_too() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let setup = Db::connect_fresh_schema(&url, "zeste_locals_pinned")
        .await
        .unwrap();
    setup
        .batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Item>()]))
        .await
        .unwrap();
    setup.batch_execute(AUDIT).await.unwrap();
    let db = Db::pinned(&url, "zeste_locals_pinned").await.unwrap();
    writes(&db).await;
    let expected: Vec<(Option<i64>, String)> = EXPECTED
        .iter()
        .map(|(u, o)| (*u, (*o).to_owned()))
        .collect();
    assert_eq!(audit(&db).await, expected);
}
