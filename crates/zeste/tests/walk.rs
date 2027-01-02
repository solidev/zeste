//! A list that does not walk its whole table (`#[resource(walk = ..)]`),
//! on 200,000 rows whose found rows are the last half: the plan of each form,
//! the same pages by both, by pages, by limit and offset and by a cursor,
//! forwards and back; a list that the walk serves; one without filters.
//!
//! Runs when `ZESTE_TEST_DATABASE_URL` is set.
#![cfg(feature = "testing")]

use serde_json::Value;
use zeste::api::{Count, Ctx, Page, PageConfig, Pagination};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, FilterSet, Resource, Serializer, actions};

/// `kind` is 0 for the first half, 1 for the second, which PostgreSQL
/// believes spread evenly; an index serves each order and the filter.
#[derive(Debug, Clone, Model)]
#[model(table = "walk_shop")]
#[index(on(kind))]
#[index(on(rank, id))]
pub struct Shop {
    pub id: i64,
    pub kind: i64,
    pub rank: i64,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Shop)]
pub struct ShopOut {
    pub id: Option<i64>,
    pub rank: Option<i64>,
}

#[derive(Debug, Default, Clone, FilterSet)]
#[filterset(model = Shop)]
pub struct ShopFilters {
    #[filter(path = Shop::kind())]
    pub kind: Option<i64>,
}

/// A resource per mode, plain and with a time no walk of the table holds
/// in.
macro_rules! lists {
    ($($name:ident $path:literal [$($args:tt)*];)*) => {$(
        #[derive(Resource)]
        #[resource(model = Shop, path = $path, out = ShopOut, filters = ShopFilters, page_size = 20, $($args)*)]
        #[rule(anyone)]
        #[ordering(by(id, rank), default("id"))]
        pub struct $name;
    )*};
}

lists! {
    PlainPages "pages" [pagination = pages, count = none];
    PlainOffsets "offsets" [pagination = limit_offset, count = none];
    PlainCursor "cursor" [pagination = cursor];
    WalkPages "walk_pages" [pagination = pages, count = none, walk = "1ms"];
    WalkOffsets "walk_offsets" [pagination = limit_offset, count = none, walk = "1ms"];
    WalkCursor "walk_cursor" [pagination = cursor, walk = "1ms"];
    Patient "patient" [pagination = cursor, walk = "20s"];
}

#[derive(Resource)]
#[resource(model = Shop, path = "shops", out = ShopOut, actions)]
#[rule(anyone)]
pub struct Shops;

#[actions]
impl Shops {
    /// A list of an action's own, walked for a while too.
    #[action(GET)]
    pub async fn rare(ctx: &Ctx) -> Result<Page<i64>, zeste::api::ApiError> {
        let query = Query::<Shop>::new()
            .filter(Shop::kind().eq(1))
            .order_by([Shop::id().asc()]);
        let config = PageConfig::DEFAULT
            .by(Pagination::Pages)
            .counted(Count::None)
            .walking(std::time::Duration::from_millis(1));
        Ok(ctx.paginate(query, config).await?.map(|shop| shop.id))
    }
}

async fn database(schema: &str) -> Option<(Application, Db)> {
    let app = Application::new("Walk", "1").api(
        zeste::api::Api::new("walk")
            .resource::<PlainPages>()
            .resource::<PlainOffsets>()
            .resource::<PlainCursor>()
            .resource::<WalkPages>()
            .resource::<WalkOffsets>()
            .resource::<WalkCursor>()
            .resource::<Patient>()
            .resource::<Shops>(),
    );
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(&[zeste::schema::Table::of::<Shop>()]))
        .await
        .unwrap();
    db.batch_execute(
        "INSERT INTO walk_shop (id, kind, rank)
         SELECT n, (n > 100000)::int, n / 7 FROM generate_series(1, 200000) AS n;
         ANALYZE walk_shop;",
    )
    .await
    .unwrap();
    Some((app, db))
}

/// The answer of `uri`, and the statements it took.
async fn read(app: &Application, db: &Db, uri: &str) -> (Value, Vec<String>) {
    let (db, recording) = db.recording();
    let answer = Client::new(app, &db).get(uri).send().await;
    assert_eq!(answer.status(), 200, "{uri}: {}", answer.text());
    (answer.json(), recording.statements())
}

fn found_first(statements: &[String]) -> bool {
    statements.iter().any(|sql| sql.contains("MATERIALIZED"))
}

/// The page at `query` of the plain list and of the one that walks for a
/// while: the same, the second found first (but from a cursor's position,
/// where the rows found are next to it: the walk ends in time).
async fn same(app: &Application, db: &Db, path: &str, query: &str) -> Value {
    let (plain, walked) = read(app, db, &format!("/{path}?{query}")).await;
    assert!(!found_first(&walked));
    let (page, statements) = read(app, db, &format!("/walk_{path}?{query}")).await;
    assert_eq!(page, plain, "{path}?{query}");
    assert!(
        found_first(&statements) || query.contains("cursor="),
        "{path}?{query}: {statements:?}"
    );
    assert!(!page["results"].as_array().unwrap().is_empty());
    page
}

#[tokio::test]
async fn the_same_pages_found_first() {
    let Some((app, db)) = database("zeste_walk").await else {
        return;
    };
    for query in ["kind=1", "kind=1&page=2", "kind=1&page=3&ordering=rank"] {
        same(&app, &db, "pages", query).await;
    }
    for query in ["kind=1&offset=40", "kind=1&limit=5&ordering=rank"] {
        same(&app, &db, "offsets", query).await;
    }
    for ordering in ["id", "rank"] {
        // Forwards to the end, then back.
        let mut query = format!("kind=1&ordering={ordering}");
        let mut pages = Vec::new();
        for way in ["next", "next", "prev", "prev"] {
            let page = same(&app, &db, "cursor", &query).await;
            let cursor = page["nav"][way].as_str().unwrap().to_owned();
            query = format!("kind=1&ordering={ordering}&cursor={cursor}");
            pages.push(page["results"].clone());
        }
        assert_eq!(pages[1], pages[3]);
        assert_ne!(pages[0], pages[1]);
    }
    let (page, statements) = read(&app, &db, "/shops/rare").await;
    assert!(found_first(&statements));
    assert_eq!(page["results"][0], 100_001);
}

/// A walk that ends in time is the answer; a list without filters is read
/// as if nothing was said, by one statement without a transaction.
#[tokio::test]
async fn when_the_walk_is_the_answer() {
    let Some((app, db)) = database("zeste_walk_patient").await else {
        return;
    };
    let (page, statements) = read(&app, &db, "/patient?kind=1").await;
    assert_eq!(page["results"][0]["id"], 100_001);
    assert_eq!(statements.len(), 1, "{statements:?}");
    let (page, statements) = read(&app, &db, "/walk_cursor").await;
    assert_eq!(page["results"][0]["id"], 1);
    assert_eq!(statements.len(), 1, "{statements:?}");
    // From a position, no filter either.
    let next = page["nav"]["next"].as_str().unwrap();
    let (_, statements) = read(&app, &db, &format!("/walk_cursor?cursor={next}")).await;
    assert_eq!(statements.len(), 1, "{statements:?}");
}

async fn plan(db: &Db, query: &Query<Shop>) -> String {
    let sql = query.to_sql().unwrap();
    let lines: Vec<(String,)> = db
        .query_sql(&format!("EXPLAIN {}", sql.text), &sql.params)
        .await
        .unwrap();
    lines.into_iter().map(|(line,)| line + "\n").collect()
}

/// The trap itself: as it is, the query walks the key's index; its rows
/// found first, it reads the filter's.
#[tokio::test]
async fn the_plan_of_each_form() {
    let Some((_, db)) = database("zeste_walk_plan").await else {
        return;
    };
    let query = Query::<Shop>::new()
        .filter(Shop::kind().eq(1))
        .order_by([Shop::id().asc()])
        .limit(20);
    let walked = plan(&db, &query).await;
    assert!(
        walked.contains("walk_shop_pkey") && walked.contains("Filter"),
        "{walked}"
    );
    let found = plan(&db, &query.clone().found_first()).await;
    assert!(
        found.contains("CTE Scan on found") && !found.contains("walk_shop_pkey"),
        "{found}"
    );
    let rows = |rows: Vec<Shop>| rows.into_iter().map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(
        rows(db.all(&query).await.unwrap()),
        rows(db.all(&query.found_first()).await.unwrap())
    );
}
