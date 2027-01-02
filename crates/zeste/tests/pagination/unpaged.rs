//! A list without pagination (`pagination = none`): a bare array, filtered,
//! searched, ordered and its fields chosen as any list; a 400 beyond its
//! `max_rows`; its export; its OpenAPI answer; what `zeste check` says of
//! `max_rows` when the application's default is none; what `dbcheck` says
//! of a table larger than it.

use super::*;

/// Every event: 23, 30 at most.
#[derive(Resource)]
#[resource(model = Event, path = "every", out = EventOut, pagination = none, max_rows = 30)]
#[rule(anyone)]
#[search(Event::name())]
#[ordering(by(id, day), default("day"))]
pub struct EventEvery;

/// The same, 5 at most: an unfiltered list is refused.
#[derive(Resource)]
#[resource(model = Event, path = "few", out = EventOut, pagination = none, max_rows = 5)]
#[rule(anyone)]
#[search(Event::name())]
pub struct EventFew;

/// Its pagination not said, `max_rows` for the application's default.
#[derive(Resource)]
#[resource(model = Place, path = "places", out = PlaceOut, max_rows = 10)]
#[rule(anyone)]
pub struct PlaceEvery;

/// Its pagination not said, nor `max_rows`.
#[derive(Resource)]
#[resource(model = Place, path = "places_unsaid", out = PlaceOut)]
#[rule(anyone)]
pub struct PlaceUnsaid;

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Place)]
pub struct PlaceOut {
    pub id: Option<i64>,
    pub name: Option<String>,
}

fn unpaged_app() -> Application {
    Application::new("Unpaged", "1").api(
        zeste::api::Api::new("paging")
            .resource::<EventEvery>()
            .resource::<EventFew>(),
    )
}

/// The events' database, served by the application without pagination.
async fn unpaged(schema: &str) -> Option<(Application, Db)> {
    let (_, db) = database(schema).await?;
    Some((unpaged_app(), db))
}

/// The ids of an array of events.
fn array_ids(rows: &Value) -> Vec<i64> {
    rows.as_array()
        .expect("a bare array")
        .iter()
        .map(|r| r["id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn a_list_without_pagination_answers_an_array() {
    let Some((app, db)) = unpaged("paging_unpaged").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let rows = get(&client, "/every").await;
    assert_eq!(array_ids(&rows), ordered(&db, "e.day").await);
    let rows = get(&client, "/every?ordering=-id").await;
    assert_eq!(array_ids(&rows), ordered(&db, "e.id DESC").await);
    // The pagination's parameters are unknown to it: ignored.
    let rows = get(&client, "/every?page=2&page_size=3&limit=1&offset=4").await;
    assert_eq!(array_ids(&rows).len(), 23);
    let rows = get(&client, "/every?fields=id").await;
    assert_eq!(rows[0].as_object().unwrap().len(), 1, "{rows}");
    let rows = get(&client, "/every?search=event%20B").await;
    assert!(!array_ids(&rows).is_empty());
    assert!(array_ids(&rows).len() < 23);
}

#[tokio::test]
async fn beyond_max_rows_a_list_is_refused() {
    let Some((app, db)) = unpaged("paging_unpaged_few").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let answer = client.get("/few").send().await;
    assert_eq!(answer.status(), 400);
    assert_eq!(
        answer.json()["detail"],
        "23 rows: more than this list answers (5). Filter it."
    );
    // Filtered under its guard, it answers.
    let rows = get(&client, "/few?search=event%20B").await;
    assert_eq!(array_ids(&rows), [15], "{rows}");
    // Uncounted by the application, the 400 says "more than".
    let app = unpaged_app().count(Count::None);
    let client = Client::new(&app, &db);
    let answer = client.get("/few").send().await;
    assert_eq!(
        answer.json()["detail"],
        "More than 5 rows: more than this list answers (5). Filter it."
    );
}

#[tokio::test]
async fn an_export_of_it_reads_every_row_streamed() {
    let Some((app, db)) = unpaged("paging_unpaged_export").await else {
        return;
    };
    let app = app.with(zeste::api::export::Csv::excel());
    let client = Client::new(&app, &db);
    // A page asked of it is no page: every row.
    let answer = client.get("/every?format=csv&page_size=2").send().await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    assert_eq!(answer.text().lines().count(), 24);
    // A CSV is streamed: not capped by the list's most rows.
    let answer = client.get("/few?format=csv").send().await;
    assert!(answer.is_streamed());
    assert_eq!(answer.text().lines().count(), 24);
    // The application's cap, counted first.
    let client = Client::new(&app.clone().export_max_rows(5), &db);
    let answer = client.get("/few?format=csv").send().await;
    assert_eq!(answer.status(), 400);
    assert_eq!(
        answer.json()["detail"],
        "23 rows: more than an export answers (5). Filter it."
    );
}

#[test]
fn the_document_says_an_array() {
    let document = unpaged_app().openapi();
    let get = &document["paths"]["/every"]["get"];
    let parameters: Vec<&str> = get["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    for name in ["page", "page_size", "limit", "offset", "cursor"] {
        assert!(!parameters.contains(&name), "{name}: {parameters:?}");
    }
    let schema = &get["responses"]["200"]["content"]["application/json"]["schema"];
    assert_eq!(schema["type"], "array");
    assert_eq!(schema["items"]["$ref"], "#/components/schemas/EventOut");
}

/// Read within a time, where the application's lists have no pages.
#[derive(Resource)]
#[resource(model = Place, path = "walked", out = PlaceOut, max_rows = 5, walk = "300ms")]
#[rule(anyone)]
pub struct PlaceWalked;

#[test]
fn check_says_a_walk_without_pages() {
    let (problems, _) = Application::new("Unpaged", "1")
        .pagination(Pagination::None)
        .api(zeste::api::Api::new("paging").resource::<PlaceWalked>())
        .pagination_problems();
    assert_eq!(
        problems,
        [
            "/walked: `walk` is how long a page is looked for, and the application's lists have \
          no pages (`Pagination::None`): remove `walk`, or give this one a pagination, \
          `#[resource(pagination = pages)]`"
        ]
    );
}

#[test]
fn check_says_a_missing_or_unread_max_rows() {
    let app = |pagination| {
        Application::new("Unpaged", "1").pagination(pagination).api(
            zeste::api::Api::new("paging")
                .resource::<PlaceEvery>()
                .resource::<PlaceUnsaid>()
                .resource::<EventEvery>(),
        )
    };
    let (problems, _) = app(Pagination::None).pagination_problems();
    assert_eq!(
        problems,
        [
            "/places_unsaid: the application's lists are not paginated (`Pagination::None`), so \
          this one answers every row: say how many at most, `#[resource(max_rows = 500)]`, or \
          give it a pagination, `#[resource(pagination = pages)]`"
        ]
    );
    let (problems, _) = app(Pagination::Pages).pagination_problems();
    assert_eq!(
        problems,
        [
            "/places: `max_rows = 10` caps a list without pagination, and this one is paginated \
          by the application's default (`pages`): remove `max_rows`, or say \
          `#[resource(pagination = none)]`"
        ]
    );
}

#[tokio::test]
async fn the_application_default_none_answers_arrays() {
    let Some((_, db)) = database("paging_unpaged_default").await else {
        return;
    };
    let app = Application::new("Unpaged", "1")
        .pagination(Pagination::None)
        .api(zeste::api::Api::new("paging").resource::<PlaceEvery>());
    let client = Client::new(&app, &db);
    let rows = get(&client, "/places").await;
    assert_eq!(array_ids(&rows), [1, 2, 3]);
}

#[cfg(feature = "cli")]
#[tokio::test]
async fn dbcheck_warns_of_a_table_beyond_max_rows() {
    let Some((app, db)) = unpaged("paging_unpaged_dbcheck").await else {
        return;
    };
    // The events analyzed: PostgreSQL estimates 23 rows, more than the
    // 5 of `/few`, fewer than the 30 of `/every`.
    let warnings = zeste::cli::unpaged_warnings(&app, &db).await.unwrap();
    assert_eq!(
        warnings,
        [
            "warning: /few answers at most 5 rows, and its table `paging_event` holds about 23: \
          an unfiltered list is refused. Raise `max_rows`, or paginate it"
        ]
    );
}
