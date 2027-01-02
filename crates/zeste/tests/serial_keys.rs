//! A key numbered by a sequence of its own (`bigserial`, what databases not
//! made by zeste have) is read as the key of a model: the database gives it.

use zeste::migrations::State;
use zeste::prelude::*;
use zeste::schema::Table;

#[derive(Debug, Clone, Model)]
#[model(table = "sk_message")]
pub struct Message {
    pub id: i64,
    pub subject: String,
}

const OLD: &str = "
    CREATE TABLE sk_message (id bigserial PRIMARY KEY, subject text NOT NULL);
    CREATE SEQUENCE sk_shared;
    CREATE TABLE sk_other (id bigint PRIMARY KEY DEFAULT nextval('sk_shared'),
        rank serial NOT NULL);";

#[tokio::test]
async fn a_serial_key_is_a_plain_key() {
    let Some(db) = zeste::testing::empty_schema("serial_keys").await else {
        return;
    };
    db.batch_execute(OLD).await.unwrap();
    let schema: Vec<(String,)> = db
        .query_sql("SELECT current_schema()::text", &[])
        .await
        .unwrap();
    let found = db.inspect(&schema[0].0).await.unwrap();
    assert!(found.problems.is_empty(), "{:?}", found.problems);

    let key = found
        .state
        .table("sk_message")
        .unwrap()
        .column("id")
        .unwrap();
    assert!(!key.manual_key);
    assert_eq!(key.default, None);
    let model = State::of(&[Table::of::<Message>()]);
    assert_eq!(
        model.table("sk_message").unwrap(),
        found.state.table("sk_message").unwrap()
    );

    // A sequence that is not the key's own stays, and is said.
    let other = found.state.table("sk_other").unwrap();
    assert!(other.column("id").unwrap().manual_key);
    for column in ["id", "rank"] {
        assert!(other.column(column).unwrap().default.is_some());
        let said = format!("sk_other.{column} takes its values from a sequence");
        assert!(
            found.notes.iter().any(|note| note.starts_with(&said)),
            "{:?}",
            found.notes
        );
    }
}
