//! Typed JSON columns on PostgreSQL: a list's containment and a map's
//! keys run, a key of choices, the GIN index a containment uses.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.

use std::collections::BTreeMap;

use zeste::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, TextChoices)]
pub enum Gamme {
    #[choice("1G", "Fresh")]
    Fresh,
    #[choice("4G", "Cut")]
    Cut,
}

#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub lines: i64,
    #[serde(default)]
    pub storages: Vec<i64>,
    #[serde(default)]
    pub gammes: BTreeMap<Gamme, i64>,
}

#[derive(Debug, Clone, Model)]
#[model(table = "json_mapping")]
pub struct Mapping {
    pub id: i64,
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub stats: Json<Stats>,
}

async fn schema(name: &str) -> Option<Db> {
    let url = zeste::db::testing::database_url()?;
    Some(
        Db::connect_fresh_schema(&url, name)
            .await
            .expect("a schema"),
    )
}

/// The keys of the mappings `cond` keeps.
async fn ids(db: &Db, cond: Cond) -> Vec<i64> {
    let q = Query::<Mapping>::new()
        .filter(cond)
        .order_by([Mapping::id().asc()]);
    db.all(&q)
        .await
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect()
}

fn stats(lines: i64, storages: &[i64], gammes: &[(Gamme, i64)]) -> Json<Stats> {
    Json(Stats {
        lines,
        storages: storages.to_vec(),
        gammes: gammes.iter().copied().collect(),
    })
}

#[tokio::test]
async fn lists_and_maps_are_queried_by_their_types() {
    let Some(db) = schema("zeste_json_columns").await else {
        return;
    };
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Mapping>()],
    ))
    .await
    .unwrap();
    for (lines, storages, gammes) in [
        (1, &[12, 14][..], &[(Gamme::Fresh, 10)][..]),
        (5, &[14][..], &[(Gamme::Cut, 11_346_588_000)][..]),
        (3, &[][..], &[][..]),
    ] {
        let insert =
            Insert::<Mapping>::new().value(Mapping::stats(), stats(lines, storages, gammes));
        db.insert(&insert).await.unwrap();
    }
    db.execute_sql(
        "INSERT INTO json_mapping (stats) VALUES ('{\"lines\": 0}')",
        &[],
    )
    .await
    .unwrap();
    let s = Mapping::stats();
    assert_eq!(ids(&db, s.storages().contains([14])).await, [1, 2]);
    assert_eq!(ids(&db, s.storages().overlaps([12, 99])).await, [1]);
    assert_eq!(ids(&db, s.storages().len().eq(0)).await, [3, 4]);
    assert_eq!(ids(&db, s.storages().is_empty()).await, [3, 4]);
    assert_eq!(ids(&db, s.gammes().has_key(Gamme::Cut)).await, [2]);
    assert_eq!(
        ids(&db, s.gammes().get(Gamme::Cut).gt(1_000_000_000)).await,
        [2]
    );
    assert_eq!(ids(&db, s.gammes().is_empty()).await, [3, 4]);
    assert_eq!(ids(&db, s.storages().at(1).eq(14)).await, [1]);
    // The rows read back as written; the one written by SQL, by serde's
    // defaults.
    let all = db
        .all(&Query::<Mapping>::new().order_by([Mapping::id().asc()]))
        .await
        .unwrap();
    assert_eq!(all[1].stats.gammes[&Gamme::Cut], 11_346_588_000);
    assert_eq!(all[3].stats, stats(0, &[], &[]));
}

#[tokio::test]
async fn a_containment_is_served_by_the_column_s_gin_index() {
    let Some(db) = schema("zeste_json_columns_gin").await else {
        return;
    };
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Mapping>()],
    ))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO json_mapping (stats) \
         SELECT jsonb_build_object('lines', n, 'storages', jsonb_build_array(n % 500)) \
         FROM generate_series(1, 10000) AS n; \
         CREATE INDEX json_mapping_stats_gin ON json_mapping USING gin (stats jsonb_path_ops); \
         ANALYZE json_mapping;",
    )
    .await
    .unwrap();
    let sql = Query::<Mapping>::new()
        .filter(Mapping::stats().storages().contains([42]))
        .to_sql()
        .unwrap();
    let plan: Vec<(String,)> = db
        .query_sql(&format!("EXPLAIN {}", sql.text), &sql.params)
        .await
        .unwrap();
    let plan: Vec<String> = plan.into_iter().map(|(line,)| line).collect();
    assert!(
        plan.iter()
            .any(|line| line.contains("json_mapping_stats_gin")),
        "{plan:#?}"
    );
}

#[tokio::test]
async fn dbcheck_says_the_rows_that_are_not_their_type() {
    let Some(db) = schema("zeste_json_columns_check").await else {
        return;
    };
    let table = zeste::schema::Table::of::<Mapping>();
    db.batch_execute(&zeste::schema::ddl(std::slice::from_ref(&table)))
        .await
        .unwrap();
    db.batch_execute(
        "INSERT INTO json_mapping (stats) VALUES \
         ('{\"lines\": 1}'), ('{\"lines\": \"x\"}'), ('{\"lines\": 2, \"storages\": [1, \"a\"]}'), \
         ('{\"lines\": 3, \"storages\": [\"b\"]}'), ('{}');",
    )
    .await
    .unwrap();
    let found = db
        .check_json(std::slice::from_ref(&table), None)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    let text = found[0].to_string();
    assert_eq!(
        text,
        "json_mapping.stats: 4 rows of 5 are not a Stats\n  \
         .: missing field `lines`   1 rows (keys 5)\n  \
         lines: invalid type: string, expected i64   1 rows (keys 2)\n  \
         storages[]: invalid type: string, expected i64   2 rows (keys 3, 4)"
    );
    // The first rows only.
    let some = db
        .check_json(std::slice::from_ref(&table), Some(2))
        .await
        .unwrap();
    assert_eq!(some[0].read, 2);
    // At run time, the row cannot be read: the error says where.
    let error = db
        .all(&Query::<Mapping>::new())
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("at `lines`"), "{error}");
}
