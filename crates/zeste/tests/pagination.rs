//! The three paginations on PostgreSQL: pages, limit and offset, a cursor;
//! the counts (exact, PostgreSQL's estimate, none); the cursor's mixed
//! directions, its nulls, its previous pages, its ordering bound to it;
//! exports through any mode; `ctx.paginate` in an action; what `zeste
//! check` says. Through zeste's test client.
//!
//! A table of a million rows, with timings at depth (offset against
//! cursor, exact count against estimate), runs when `ZESTE_TEST_LARGE` is
//! set: `ZESTE_TEST_LARGE=1000000 cargo test -p zeste --all-features --test
//! pagination large -- --nocapture`.
//!
//! The models, the application, the helpers and the tests of pages, limit
//! and offset, counts, actions and exports are here; in `pagination/`: the
//! cursor, what `zeste check` says, a list without pagination, a million
//! rows.
#![cfg(feature = "testing")]

use base64::Engine as _;
use jiff::civil::Date;
use serde_json::{Value, json};
use zeste::api::{ApiError, Count, Ctx, Page, PageConfig, Pagination};
use zeste::db::types::EnumValue;
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource, Serializer, actions};

#[derive(Debug, Clone, Model)]
#[model(table = "paging_place")]
pub struct Place {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "paging_event")]
#[index(on(day, id))]
pub struct Event {
    pub id: i64,
    pub day: Date,
    pub name: String,
    /// Null for some: where a cursor must place them.
    pub rank: Option<i64>,
    #[fk(Place, reverse = events)]
    pub place_id: Option<i64>,
    /// A time of day and a length of time: a cursor holds them too.
    pub starts: Option<jiff::civil::Time>,
    pub length: Option<zeste::db::types::Interval>,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Event)]
pub struct EventOut {
    pub id: Option<i64>,
    pub day: Option<Date>,
    pub name: Option<String>,
    pub rank: Option<Option<i64>>,
}

/// Pages, counted (zeste's default).
#[derive(Resource)]
#[resource(model = Event, path = "pages", out = EventOut, page_size = 4)]
#[rule(anyone)]
#[ordering(by(id, day, name), default("day"))]
pub struct EventPages;

/// Pages, not counted.
#[derive(Resource)]
#[resource(model = Event, path = "uncounted", out = EventOut, page_size = 4, count = none)]
#[rule(anyone)]
#[ordering(by(id, day), default("day"))]
pub struct EventUncounted;

/// Limit and offset, the count estimated.
#[derive(Resource)]
#[resource(
    model = Event,
    path = "offsets",
    out = EventOut,
    page_size = 4,
    pagination = limit_offset,
    count = estimate
)]
#[rule(anyone)]
#[ordering(by(id, day), default("day"))]
pub struct EventOffsets;

/// Limit and offset, counted.
#[derive(Resource)]
#[resource(model = Event, path = "counted_offsets", out = EventOut, page_size = 4, pagination = limit_offset)]
#[rule(anyone)]
#[ordering(by(id, day), default("day"))]
pub struct EventCountedOffsets;

/// A cursor: by day backwards and name forwards (mixed directions), by a
/// nullable rank, by the place's name (through a nullable key).
#[derive(Resource)]
#[resource(
    model = Event,
    path = "events",
    out = EventOut,
    page_size = 4,
    pagination = cursor,
    actions
)]
#[rule(anyone)]
#[search(Event::name())]
#[ordering(
    by(id, day, name, rank, starts, length, place = Event::place().name()),
    default("-day", "name")
)]
pub struct EventCursor;

/// Sizes, as choices: texts in SQL, ordered as texts (`large`, `medium`,
/// `small`), not in the order they are declared.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, zeste::TextChoices)]
pub enum Size {
    #[default]
    #[choice("small")]
    Small,
    #[choice("medium")]
    Medium,
    #[choice("large")]
    Large,
}

/// The columns a cursor holds beyond the scalars: choices, a PostgreSQL
/// enum (`paging_mood`, ordered as declared: `sad`, `ok`, `happy`),
/// nullable or not, a typed key; and two it cannot hold.
#[derive(Debug, Clone, Model)]
#[model(table = "paging_parcel")]
pub struct Parcel {
    pub id: ParcelId,
    #[column(max_length = 10)]
    pub size: Size,
    #[column(max_length = 10)]
    pub wrap: Option<Size>,
    #[column(sql = "paging_mood")]
    pub mood: EnumValue,
    #[column(sql = "paging_mood")]
    pub feel: Option<EnumValue>,
    #[fk(Place)]
    pub place_id: Option<zeste::table_key!("paging_place")>,
    pub tags: Vec<String>,
    pub data: Json,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Parcel)]
pub struct ParcelOut {
    pub id: Option<ParcelId>,
}

#[derive(Resource)]
#[resource(model = Parcel, path = "parcels", out = ParcelOut, page_size = 3, pagination = cursor)]
#[rule(anyone)]
#[ordering(by(id, size, wrap, mood, feel, place_id), default("size"))]
pub struct ParcelCursor;

/// Its paginations not said: by a cursor where the application's default
/// is one, ordered by an array, by JSON written by hand, and by choices.
#[derive(Resource)]
#[resource(model = Parcel, path = "tagged", out = ParcelOut)]
#[rule(anyone)]
#[ordering(by(size, tags, data = Parcel::data().asc(), mood))]
pub struct ParcelTagged;

// ANCHOR: paginate
/// An event, in brief: what `ranked` answers.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Brief {
    pub id: i64,
    pub name: String,
}

#[actions]
impl EventCursor {
    /// The events of a rank, by a cursor of the action's own: a page from
    /// `ctx.paginate`.
    #[action(GET)]
    pub async fn ranked(ctx: &Ctx) -> Result<Page<Brief>, ApiError> {
        let query = Query::<Event>::new()
            .filter(Event::rank().is_not_null())
            .order_by([Event::rank().desc()]);
        let page = ctx
            .paginate(query, PageConfig::DEFAULT.by(Pagination::Cursor))
            .await?;
        Ok(page.map(|e| Brief {
            id: e.id,
            name: e.name,
        }))
    }
}
// ANCHOR_END: paginate

fn app() -> Application {
    Application::new("Pagination", "1").api(
        zeste::api::Api::new("paging")
            .resource::<EventPages>()
            .resource::<EventUncounted>()
            .resource::<EventOffsets>()
            .resource::<EventCountedOffsets>()
            .resource::<EventCursor>(),
    )
}

/// 23 events over 6 days, ranks null for some, places null for some.
async fn database(schema: &str) -> Option<(Application, Db)> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Place>(),
        zeste::schema::Table::of::<Event>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO paging_place (id, name) VALUES (1, 'Brest'), (2, 'Albi'), (3, 'Caen');
         INSERT INTO paging_event (id, day, name, rank, place_id, starts, length)
         SELECT n, DATE '2026-12-01' + (n % 6), 'event ' || chr(65 + (n * 7) % 26),
                CASE WHEN n % 4 = 0 THEN NULL ELSE n % 5 END,
                CASE WHEN n % 5 = 0 THEN NULL ELSE 1 + n % 3 END,
                TIME '08:00' + (n % 7) * INTERVAL '45 minutes 0.5 seconds',
                CASE WHEN n % 6 = 0 THEN NULL ELSE (n % 4) * INTERVAL '1 day 90 minutes' END
         FROM generate_series(1, 23) AS n;
         ANALYZE paging_event;",
    )
    .await
    .unwrap();
    Some((app, db))
}

/// 17 parcels: sizes, wraps (null for some), moods and feelings (null for
/// some), places (null for some).
async fn parcels(schema: &str) -> Option<(Application, Db)> {
    let app = Application::new("Parcels", "1")
        .api(zeste::api::Api::new("paging").resource::<ParcelCursor>());
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute("CREATE TYPE paging_mood AS ENUM ('sad', 'ok', 'happy');")
        .await
        .unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Place>(),
        zeste::schema::Table::of::<Parcel>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO paging_place (id, name) VALUES (1, 'Brest'), (2, 'Albi'), (3, 'Caen');
         INSERT INTO paging_parcel (id, size, wrap, mood, feel, place_id, tags, data)
         SELECT n,
                (ARRAY['small', 'medium', 'large'])[1 + n % 3],
                CASE WHEN n % 4 = 0 THEN NULL ELSE (ARRAY['small', 'medium', 'large'])[1 + n % 2] END,
                (ARRAY['sad', 'ok', 'happy'])[1 + (n * 7) % 3]::paging_mood,
                CASE WHEN n % 5 = 0 THEN NULL ELSE (ARRAY['sad', 'ok', 'happy'])[1 + n % 3]::paging_mood END,
                CASE WHEN n % 6 = 0 THEN NULL ELSE 1 + n % 3 END,
                ARRAY['t' || n], jsonb_build_object('n', n)
         FROM generate_series(1, 17) AS n;",
    )
    .await
    .unwrap();
    Some((app, db))
}

/// The parcels' ids in the order SQL gives, the key closing it.
async fn parcels_ordered(db: &Db, order: &str) -> Vec<i64> {
    let rows: Vec<(i64,)> = db
        .query_sql(
            &format!("SELECT id FROM paging_parcel ORDER BY {order}"),
            &[],
        )
        .await
        .unwrap();
    rows.into_iter().map(|(id,)| id).collect()
}

fn ids(page: &Value) -> Vec<i64> {
    page["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_i64().unwrap())
        .collect()
}

/// The ids in the order SQL gives, the key closing it (ascending, or as
/// the order says).
async fn ordered(db: &Db, order: &str) -> Vec<i64> {
    let rows: Vec<(i64,)> = db
        .query_sql(
            &format!(
                "SELECT e.id FROM paging_event e LEFT JOIN paging_place p ON p.id = e.place_id \
                 ORDER BY {order}{}",
                if order.contains("e.id") { "" } else { ", e.id" }
            ),
            &[],
        )
        .await
        .unwrap();
    rows.into_iter().map(|(id,)| id).collect()
}

async fn get(client: &Client, uri: &str) -> Value {
    let answer = client.get(uri).send().await;
    assert_eq!(answer.status(), 200, "{uri}: {}", answer.text());
    answer.json()
}

/// Follows `next` from the first page, then `prev` back from the last:
/// every row once each way, in the ordering's order.
async fn walk(client: &Client, query: &str) -> (Vec<i64>, Vec<i64>) {
    walk_on(client, "events", query).await
}

/// The same on the list at `path`.
async fn walk_on(client: &Client, path: &str, query: &str) -> (Vec<i64>, Vec<i64>) {
    let sep = if query.is_empty() { "" } else { "&" };
    let mut page = get(client, &format!("/{path}?{query}")).await;
    assert_eq!(
        page["nav"]["prev"],
        Value::Null,
        "the first page has no prev"
    );
    let mut forward = ids(&page);
    let mut pages = vec![page.clone()];
    while let Some(next) = page["nav"]["next"].as_str().map(str::to_owned) {
        page = get(client, &format!("/{path}?{query}{sep}cursor={next}")).await;
        forward.extend(ids(&page));
        pages.push(page.clone());
        assert!(
            pages.len() < 50,
            "?{query}: the cursor loops ({next}): {pages:?}"
        );
    }
    // And back, page by page: the same pages.
    let mut backward = ids(&page);
    let mut at = pages.len() - 1;
    while let Some(prev) = page["nav"]["prev"].as_str() {
        page = get(client, &format!("/{path}?{query}{sep}cursor={prev}")).await;
        at -= 1;
        assert_eq!(
            ids(&page),
            ids(&pages[at]),
            "the page before is the one read before"
        );
        let mut before = ids(&page);
        before.extend(backward);
        backward = before;
    }
    assert_eq!(at, 0, "back to the first page");
    (forward, backward)
}

#[tokio::test]
async fn pages_as_before() {
    let Some((app, db)) = database("paging_pages").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let page = get(&client, "/pages?page=2").await;
    assert_eq!(
        page["parameters"],
        json!({ "page": "page", "pagesize": "page_size" })
    );
    assert_eq!(
        page["nav"],
        json!({ "size": 4, "page": 2, "next": 3, "prev": 1, "count": 23, "pages": 6 })
    );
    assert_eq!(ids(&page), ordered(&db, "e.day").await[4..8]);
    let last = get(&client, "/pages?page=last").await;
    assert_eq!(
        (last["nav"]["page"].as_u64(), ids(&last).len()),
        (Some(6), 3)
    );
    // The test client follows the pages.
    let first = client.list::<EventPages>().await;
    let second = first.next().expect("a next page").await;
    assert_eq!(second.nav()["page"], 2);
    assert!(second.prev().is_some());
    assert!(first.prev().is_none());
}

#[tokio::test]
async fn pages_not_counted() {
    let Some((app, db)) = database("paging_uncounted").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let page = get(&client, "/uncounted?page=2").await;
    assert_eq!(
        page["nav"],
        json!({ "size": 4, "page": 2, "next": 3, "prev": 1, "count": null, "pages": null })
    );
    let sixth = get(&client, "/uncounted?page=6").await;
    assert_eq!(
        (ids(&sixth).len(), &sixth["nav"]["next"]),
        (3, &Value::Null)
    );
    let beyond = get(&client, "/uncounted?page=9").await;
    assert!(ids(&beyond).is_empty(), "past the end: an empty page");
    let last = client.get("/uncounted?page=last").send().await;
    assert_eq!(last.status(), 400);
    assert_eq!(
        last.json()["detail"],
        "`page=last`: this list does not count its rows, so it has no last page; follow `next` from the first."
    );
}

#[tokio::test]
async fn limit_and_offset() {
    let Some((app, db)) = database("paging_offsets").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let order = ordered(&db, "e.day").await;

    let counted = get(&client, "/counted_offsets?limit=5&offset=10").await;
    assert_eq!(
        counted["parameters"],
        json!({ "limit": "limit", "offset": "offset" })
    );
    assert_eq!(
        counted["nav"],
        json!({ "limit": 5, "offset": 10, "next": 15, "prev": 5, "count": 23 })
    );
    assert_eq!(ids(&counted), order[10..15]);
    let end = get(&client, "/counted_offsets?limit=5&offset=20").await;
    assert_eq!((&end["nav"]["next"], ids(&end).len()), (&Value::Null, 3));
    let start = get(&client, "/counted_offsets?offset=2").await;
    assert_eq!(
        start["nav"]["prev"], 0,
        "an offset under the limit goes back to 0"
    );

    // The estimate: PostgreSQL's, from the statistics ANALYZE wrote.
    let estimated = get(&client, "/offsets?limit=5&offset=20").await;
    assert_eq!(estimated["nav"]["estimate"], true);
    assert_eq!(estimated["nav"]["count"], 23);
    assert_eq!(
        estimated["nav"]["next"],
        Value::Null,
        "one row more read: none"
    );
    assert_eq!(ids(&estimated), order[20..23]);

    for wrong in ["limit=0", "limit=x", "offset=-1", "offset=a"] {
        let answer = client.get(&format!("/offsets?{wrong}")).send().await;
        assert_eq!(answer.status(), 400, "{wrong}");
    }
    assert_eq!(
        client.get("/offsets?limit=x").send().await.json()["detail"],
        "`limit` is how many rows a page holds, from 1 to 50000: `x` is not."
    );

    // The test client follows the offsets.
    let first = client.list::<EventCountedOffsets>().await;
    let second = first.next().expect("a next page").await;
    assert_eq!(second.nav()["offset"], 4);
    let back = second.prev().expect("a previous page").await;
    assert_eq!(back.nav()["offset"], 0);
}

#[tokio::test]
async fn an_action_paginates_its_own_query() {
    let Some((app, db)) = database("paging_action").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let first = get(&client, "/events/ranked?page_size=5").await;
    assert_eq!(
        first["parameters"],
        json!({ "cursor": "cursor", "pagesize": "page_size" })
    );
    let next = first["nav"]["next"].as_str().unwrap();
    let second = get(
        &client,
        &format!("/events/ranked?page_size=5&cursor={next}"),
    )
    .await;
    // The cursor names the query's ordering as a list would.
    let decoded: Value = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(next)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(decoded["o"], "-rank");
    let other = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(json!({ "o": "day", "k": "ii", "v": [3, 3], "d": "n" }).to_string());
    let refused = client
        .get(&format!("/events/ranked?cursor={other}"))
        .send()
        .await;
    assert_eq!(refused.status(), 400);
    assert_eq!(
        refused.json()["detail"],
        "This cursor was given for the ordering `day`; the request asks for `-rank`. Keep the \
         ordering while following the cursors, or start again without `cursor`."
    );
    let mut seen = ids(&first);
    seen.extend(ids(&second));
    let expected: Vec<i64> = ordered(&db, "e.rank DESC, e.id DESC")
        .await
        .into_iter()
        .filter(|id| id % 4 != 0)
        .take(10)
        .collect();
    assert_eq!(seen, expected);
}

#[tokio::test]
async fn an_export_reads_every_row_whatever_the_mode() {
    let Some((app, db)) = database("paging_export").await else {
        return;
    };
    let app = app.with(zeste::api::export::Csv::excel());
    let client = Client::new(&app, &db);
    for path in ["events", "offsets", "uncounted", "pages"] {
        let answer = client.get(&format!("/{path}?format=csv")).send().await;
        assert_eq!(answer.status(), 200, "{path}: {}", answer.text());
        assert_eq!(
            answer.text().lines().count(),
            24,
            "{path}: a header and 23 rows"
        );
    }
}

#[test]
fn the_document_says_each_mode() {
    let document = app().openapi();
    let parameters = |path: &str| -> Vec<String> {
        document["paths"][path]["get"]["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(parameters("/pages")[..2], ["page", "page_size"]);
    assert_eq!(parameters("/offsets")[..2], ["limit", "offset"]);
    assert_eq!(parameters("/events")[..2], ["cursor", "page_size"]);
    let schemas = &document["components"]["schemas"];
    let page = |path: &str| {
        document["paths"][path]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["$ref"]
            .as_str()
            .unwrap()
            .rsplit('/')
            .next()
            .unwrap()
            .to_owned()
    };
    assert_eq!(page("/pages"), "Page_of_EventOut");
    assert_eq!(page("/uncounted"), "NavUncounted_page_of_EventOut");
    assert_eq!(page("/offsets"), "OffsetNavEstimated_page_of_EventOut");
    assert_eq!(page("/events"), "CursorNav_page_of_EventOut");
    assert_eq!(
        schemas["CursorNav"]["required"],
        json!(["size", "next", "prev"])
    );
    assert_eq!(
        schemas["NavUncounted"]["properties"]["count"]["type"],
        "null"
    );
    assert_eq!(
        schemas["OffsetNavEstimated"]["required"],
        json!(["limit", "offset", "next", "prev", "count", "estimate"])
    );
}

#[path = "pagination/cursor.rs"]
mod cursor;

#[path = "pagination/check.rs"]
mod check;

#[path = "pagination/large.rs"]
mod large;

#[path = "pagination/unpaged.rs"]
mod unpaged;
