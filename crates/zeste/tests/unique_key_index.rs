//! A key that is unique has the index of its constraint, and one of its own
//! when it names it: what a Django database may have, and what
//! `zeste inspect` then writes. `on_delete = no_action` says what a key
//! without `on_delete` does.

use zeste::migrations::State;
use zeste::prelude::*;
use zeste::schema::Table;

#[derive(Debug, Clone, Model)]
#[model(table = "uki_text")]
pub struct Text {
    pub id: i64,
}

#[derive(Debug, Clone, Model)]
#[model(table = "uki_article")]
pub struct Article {
    pub id: i64,
    /// Both indexes: the constraint's, and the key's.
    #[column(unique = "uki_article_lead_uniq")]
    #[fk(Text, reverse = leads, index = "uki_article_lead")]
    pub lead_id: Option<i64>,
    /// The constraint's alone.
    #[column(unique)]
    #[fk(Text, reverse = bodies, on_delete = no_action)]
    pub body_id: Option<i64>,
}

fn tables() -> [Table; 2] {
    [Table::of::<Text>(), Table::of::<Article>()]
}

#[test]
fn a_unique_key_has_the_index_it_names() {
    let state = State::of(&tables());
    let article = state.table("uki_article").unwrap();
    let key = |name: &str| article.column(name).unwrap().references.clone().unwrap();
    assert!(!key("lead_id").unindexed);
    assert_eq!(key("lead_id").index, "uki_article_lead");
    assert!(key("body_id").unindexed);
    assert_eq!(key("body_id").on_delete, None);
}

#[tokio::test]
async fn the_database_is_what_the_models_say() {
    let Some(db) = zeste::testing::empty_schema("uki_index").await else {
        return;
    };
    let tables = tables();
    db.batch_execute(&zeste::schema::ddl(&tables))
        .await
        .unwrap();
    let names: Vec<(String,)> = db
        .query_sql(
            "SELECT indexname::text FROM pg_indexes \
             WHERE schemaname = current_schema() AND tablename = 'uki_article' ORDER BY 1",
            &[],
        )
        .await
        .unwrap();
    let names: Vec<&str> = names.iter().map(|(name,)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "uki_article_body_id_key",
            "uki_article_lead",
            "uki_article_lead_uniq",
            "uki_article_pkey"
        ]
    );
    assert_eq!(db.check_constraints(&tables).await.unwrap(), vec![]);
    // The key's own index gone, the constraint's serves the same reads:
    // nothing is missing.
    db.batch_execute("DROP INDEX uki_article_lead")
        .await
        .unwrap();
    assert_eq!(db.check_constraints(&tables).await.unwrap(), vec![]);
}
