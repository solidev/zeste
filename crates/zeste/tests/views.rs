//! Views and endpoints (DRF's `APIView` and `@api_view`): several actions
//! and methods on one path, a function of one action, segments of the
//! path, rules, bodies and answers, the cache, the audit log, a panic, the
//! OpenAPI document, `zeste routes` and `zeste check`. Served by axum and by
//! actix-web, on PostgreSQL.
#![cfg(all(
    feature = "axum",
    feature = "actix",
    feature = "audit",
    feature = "cache"
))]

use axum::body::Body;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use zeste::api::{Api, ApiError, AppState, Authenticate, BoxFuture, Ctx, Identity};
use zeste::prelude::*;
use zeste::{Application, Parameters, Resource, Serializer, View, actions, endpoint};

#[derive(Debug, Clone, Model)]
#[model(table = "views_line")]
pub struct Line {
    pub id: LineId,
    pub name: String,
}

#[derive(Debug, Clone, Model)]
#[model(table = "views_delay")]
pub struct Delay {
    pub id: i64,
    #[fk(Line)]
    pub line_id: LineId,
    pub minutes: i64,
}

#[derive(Debug, Clone, Serializer)]
#[serializer(model = Line)]
pub struct LineOut {
    pub id: Option<LineId>,
    pub name: Option<String>,
}

/// The lines.
#[derive(Resource)]
#[resource(model = Line, path = "lines", out = LineOut, actions)]
#[rule(anyone)]
pub struct LineResource;

#[actions]
impl LineResource {
    /// A line's key, by its name: a segment on a resource's action.
    #[action(GET, path = "by_name/{name}")]
    pub async fn by_name(ctx: &Ctx, #[path] name: String) -> Result<LineId, ApiError> {
        let found = ctx
            .db
            .first(&Query::<Line>::new().filter(Line::name().eq(name)))
            .await?;
        Ok(found.ok_or(ApiError::NotFound)?.id)
    }
}

/// The period the delays are counted over.
#[derive(Debug, Parameters)]
#[parameters(on(line))]
pub struct Period {
    /// At least this many minutes late.
    #[parameter(default)]
    pub at_least: i64,
}

/// Today's figures.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Summary {
    pub lines: i64,
    pub delays: i64,
}

/// What to compute again.
#[derive(Debug, serde::Deserialize, zeste::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Refresh {
    /// The figures to compute.
    pub what: String,
}

/// The refresh, accepted.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Accepted {
    pub queued: String,
}

/// A line's delays.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct LineDelays {
    pub line: LineId,
    pub minutes: Vec<i64>,
}

/// The railway's figures, for the dashboard.
///
/// What the controllers watch.
#[derive(View)]
#[view(path = "dashboard", parameters(Period))]
#[rule(staff)]
#[rule(authenticated, actions(summary, line))]
pub struct Dashboard;

#[actions]
impl Dashboard {
    /// Today's figures: lines and delays.
    #[action(GET, path = "", cached(Line, Delay))]
    pub async fn summary(ctx: &Ctx) -> Result<Summary, ApiError> {
        Ok(Summary {
            lines: ctx.db.count(&Query::<Line>::new()).await?,
            delays: ctx.db.count(&Query::<Delay>::new()).await?,
        })
    }

    /// Computes the figures again.
    #[action(POST, path = "", status = 202)]
    pub async fn refresh(_ctx: &Ctx, #[body] what: Refresh) -> Result<Accepted, ApiError> {
        if what.what != "delays" {
            return Err(ApiError::field_unchecked("what", "Only the delays."));
        }
        Ok(Accepted { queued: what.what })
    }

    /// A line's delays, the longest first.
    #[action(GET, path = "lines/{line}")]
    pub async fn line(
        ctx: &Ctx,
        #[path] line: LineId,
        #[query] most: Option<usize>,
        #[parameters] period: Period,
    ) -> Result<LineDelays, ApiError> {
        let at_least = period.at_least;
        if ctx
            .db
            .first(&Query::<Line>::new().filter(Line::id().eq(line)))
            .await?
            .is_none()
        {
            return Err(ApiError::NotFound);
        }
        let query = Query::<Delay>::new()
            .filter(Delay::line_id().eq(line))
            .filter(Delay::minutes().ge(at_least))
            .order_by([Delay::minutes().desc()])
            .select(Delay::minutes());
        let rows: Vec<(i64,)> = ctx.db.rows(&query).await?;
        let mut minutes: Vec<i64> = rows.into_iter().map(|(m,)| m).collect();
        minutes.truncate(most.unwrap_or(usize::MAX));
        Ok(LineDelays { line, minutes })
    }

    /// Fails as code can.
    #[action(GET)]
    pub async fn boom(_ctx: &Ctx) -> Result<i64, ApiError> {
        panic!("the figures are wrong")
    }
}

/// What the payments' provider sends.
#[derive(Debug, serde::Deserialize, zeste::JsonSchema)]
pub struct PaymentEvent {
    pub reference: String,
    pub amount: i64,
}

/// What it is answered.
#[derive(Debug, serde::Serialize, zeste::JsonSchema)]
pub struct Ack {
    pub received: String,
}

/// The payments' provider calls this when a payment succeeds.
#[endpoint(POST, path = "payments/webhook", rule(anyone))]
pub async fn payment_webhook(_ctx: &Ctx, #[body] event: PaymentEvent) -> Result<Ack, ApiError> {
    Ok(Ack {
        received: format!("{} {}", event.reference, event.amount),
    })
}

/// A line's name, for the signed-in: an endpoint of no domain, with a
/// segment.
#[endpoint(GET, path = "names/{line}", rule(authenticated))]
pub async fn line_name(ctx: &Ctx, #[path] line: LineId) -> Result<String, ApiError> {
    let found = ctx
        .db
        .first(&Query::<Line>::new().filter(Line::id().eq(line)))
        .await?;
    Ok(found.ok_or(ApiError::NotFound)?.name)
}

/// A delay's minutes: the segment has the function's name.
#[endpoint(GET, path = "delays/{delay}/minutes", rule(anyone))]
pub async fn delay(ctx: &Ctx, #[path] delay: i64) -> Result<i64, ApiError> {
    let found = ctx
        .db
        .first(&Query::<Delay>::new().filter(Delay::id().eq(delay)))
        .await?;
    Ok(found.ok_or(ApiError::NotFound)?.minutes)
}

/// `Bearer staff`, `Bearer user`; anything else is refused.
struct Tokens;

impl Authenticate for Tokens {
    fn authenticate<'a>(
        &'a self,
        _: &'a Db,
        authorization: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>> {
        Box::pin(async move {
            let identity = |id: i64, is_staff| Identity {
                id: id.into(),
                is_superuser: false,
                is_staff,
                groups: Vec::new(),
                group_ids: Default::default(),
                data: None,
                scope: None,
            };
            match authorization {
                None => Ok(None),
                Some("Bearer staff") => Ok(Some(identity(1, true))),
                Some("Bearer user") => Ok(Some(identity(2, false))),
                Some(_) => Err(ApiError::Unauthorized),
            }
        })
    }
}

fn app() -> Application {
    Application::new("Views", "1")
        .auth(Tokens)
        .with(zeste::audit::Audit::new())
        .with(
            zeste::cache::Cache::memory().resource::<Dashboard>(std::time::Duration::from_secs(60)),
        )
        .api(
            Api::new("network")
                .resource::<LineResource>()
                .view::<Dashboard>()
                .endpoint(payment_webhook),
        )
        .endpoint(line_name)
        .endpoint(delay)
}

async fn database(schema: &str) -> Option<(Application, AppState, Db)> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Line>(),
        zeste::schema::Table::of::<Delay>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO views_line (id, name) VALUES (1, 'North'), (2, 'South');
         INSERT INTO views_delay (id, line_id, minutes) VALUES (1, 1, 5), (2, 1, 30), (3, 2, 12);",
    )
    .await
    .unwrap();
    let state = app.state(db.clone());
    Some((app, state, db))
}

/// A request through the axum router: its status, headers and JSON.
async fn send(
    app: &Application,
    state: &AppState,
    token: Option<&str>,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (u16, Vec<(String, String)>, Value) {
    let mut request = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let request = request
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let res = app.router(state.clone()).oneshot(request).await.unwrap();
    let status = res.status().as_u16();
    let headers = res
        .headers()
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_str().unwrap_or("").to_owned()))
        .collect();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        headers,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

#[tokio::test]
async fn a_view_answers_its_actions() {
    let Some((app, state, db)) = database("views_actions").await else {
        return;
    };
    let get = |token, uri| send(&app, &state, token, "GET", uri, None);

    // Two methods on the view's own path.
    let (status, headers, body) = get(Some("staff"), "/dashboard").await;
    assert_eq!((status, &body), (200, &json!({ "lines": 2, "delays": 3 })));
    assert_eq!(header(&headers, "x-zeste-cache"), Some("miss"));
    let (_, headers, _) = get(Some("staff"), "/dashboard").await;
    assert_eq!(header(&headers, "x-zeste-cache"), Some("hit"));
    let (status, _, body) = send(
        &app,
        &state,
        Some("staff"),
        "POST",
        "/dashboard",
        Some(json!({ "what": "delays" })),
    )
    .await;
    assert_eq!((status, body), (202, json!({ "queued": "delays" })));
    // A body that is not its type, a value the action refuses.
    let (status, _, body) = send(
        &app,
        &state,
        Some("staff"),
        "POST",
        "/dashboard",
        Some(json!({ "what": "delays", "when": 1 })),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    let (status, _, body) = send(
        &app,
        &state,
        Some("staff"),
        "POST",
        "/dashboard",
        Some(json!({ "what": "lines" })),
    )
    .await;
    assert_eq!(
        (status, body),
        (400, json!({ "what": ["Only the delays."] }))
    );
    // A method the path does not have.
    let (status, _, _) = send(&app, &state, Some("staff"), "DELETE", "/dashboard", None).await;
    assert_eq!(status, 405);

    // A write to a table it reads makes the kept answer stale.
    db.batch_execute("INSERT INTO views_delay (id, line_id, minutes) VALUES (4, 2, 1)")
        .await
        .unwrap();
    let cache = state.services.get::<zeste::cache::Cache>().unwrap();
    cache.clear_table("default", "views_delay").await;
    let (_, headers, body) = get(Some("staff"), "/dashboard").await;
    assert_eq!(header(&headers, "x-zeste-cache"), Some("miss"));
    assert_eq!(body["delays"], 4);

    // A segment, typed; the view's parameters; a `#[query]`.
    let (status, _, body) = get(Some("user"), "/dashboard/lines/1?at_least=10&most=5").await;
    assert_eq!((status, body), (200, json!({ "line": 1, "minutes": [30] })));
    let (status, _, body) = get(Some("user"), "/dashboard/lines/1").await;
    assert_eq!(
        (status, body),
        (200, json!({ "line": 1, "minutes": [30, 5] }))
    );
    // A segment that is not a key names nothing; nor does a line not there.
    let (status, _, _) = get(Some("user"), "/dashboard/lines/one").await;
    assert_eq!(status, 404);
    // … before the rules: an anonymous request is told 404 too, as a
    // Django path converter that does not match.
    let (status, _, _) = get(None, "/dashboard/lines/one").await;
    assert_eq!(status, 404);
    let (status, _, _) = get(Some("user"), "/dashboard/lines/9").await;
    assert_eq!(status, 404);
    let (status, _, body) = get(Some("user"), "/dashboard/lines/1?at_least=many").await;
    assert_eq!(
        (status, body),
        (400, json!({ "at_least": ["Enter a number."] }))
    );

    // The rules: anonymous 401, signed in but not let in 403.
    let (status, _, _) = get(None, "/dashboard").await;
    assert_eq!(status, 401);
    let (status, _, _) = get(Some("wrong"), "/dashboard").await;
    assert_eq!(status, 401);
    let (status, _, _) = send(
        &app,
        &state,
        Some("user"),
        "POST",
        "/dashboard",
        Some(json!({ "what": "delays" })),
    )
    .await;
    assert_eq!(status, 403);

    // A panic is a 500.
    let (status, _, body) = get(Some("staff"), "/dashboard/boom").await;
    assert_eq!(status, 500, "{body}");
}

#[tokio::test]
async fn endpoints_and_segments_of_a_resource() {
    let Some((app, state, _db)) = database("views_endpoints").await else {
        return;
    };
    let (status, _, body) = send(
        &app,
        &state,
        None,
        "POST",
        "/payments/webhook",
        Some(json!({ "reference": "R1", "amount": 30 })),
    )
    .await;
    assert_eq!((status, body), (200, json!({ "received": "R1 30" })));
    let (status, _, _) = send(&app, &state, None, "GET", "/payments/webhook", None).await;
    assert_eq!(status, 405);

    // The application's own endpoint, with a segment.
    let (status, _, body) = send(&app, &state, Some("user"), "GET", "/names/2", None).await;
    assert_eq!((status, body), (200, json!("South")));
    let (status, _, body) = send(&app, &state, None, "GET", "/delays/2/minutes", None).await;
    assert_eq!((status, body), (200, json!(30)));
    let (status, _, _) = send(&app, &state, None, "GET", "/names/2", None).await;
    assert_eq!(status, 401);

    // A resource's action with a segment, beside its objects.
    let (status, _, body) = send(&app, &state, None, "GET", "/lines/by_name/North", None).await;
    assert_eq!((status, body), (200, json!(1)));
    let (status, _, _) = send(&app, &state, None, "GET", "/lines/by_name/East", None).await;
    assert_eq!(status, 404);
    let (status, _, body) = send(&app, &state, None, "GET", "/lines/2", None).await;
    assert_eq!((status, body["name"].clone()), (200, json!("South")));
}

#[tokio::test]
async fn the_hooks_see_the_view_and_its_action() {
    let Some((app, state, db)) = database("views_audit").await else {
        return;
    };
    send(
        &app,
        &state,
        Some("user"),
        "GET",
        "/dashboard/lines/1?most=1",
        None,
    )
    .await;
    send(
        &app,
        &state,
        None,
        "POST",
        "/payments/webhook",
        Some(json!({ "reference": "R2", "amount": 1 })),
    )
    .await;
    let audit = state.services.get::<zeste::audit::Audit>().unwrap();
    audit.flush().await;
    use zeste::audit::AuditRow;
    let rows = db
        .all(&Query::<AuditRow>::all().order_by([AuditRow::id().asc()]))
        .await
        .unwrap();
    let seen: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.resource.as_str(),
                r.operation.as_str(),
                r.url.as_str(),
                r.status,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("dashboard", "line", "/dashboard/lines/1?most=1", 200),
            (
                "payments/webhook",
                "payment_webhook",
                "/payments/webhook",
                200
            ),
        ]
    );
    assert_eq!(rows[0].user_id, Some(2));
}

#[actix_web::test]
async fn actix_serves_views_beside_resources() {
    use actix_web::{App, test, web};
    let Some((app, state, _db)) = database("views_actix").await else {
        return;
    };
    let service = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(|cfg| app.configure(cfg)),
    )
    .await;
    let call = |request: test::TestRequest| {
        let service = &service;
        async move {
            let res = test::call_service(service, request.to_request()).await;
            let status = res.status().as_u16();
            let bytes = test::read_body(res).await;
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let staff = ("authorization", "Bearer staff");
    let (status, body) = call(
        test::TestRequest::get()
            .uri("/dashboard")
            .insert_header(staff),
    )
    .await;
    assert_eq!((status, body), (200, json!({ "lines": 2, "delays": 3 })));
    let (status, body) = call(
        test::TestRequest::post()
            .uri("/dashboard")
            .insert_header(staff)
            .set_json(json!({ "what": "delays" })),
    )
    .await;
    assert_eq!((status, body), (202, json!({ "queued": "delays" })));
    let (status, body) = call(
        test::TestRequest::get()
            .uri("/dashboard/lines/2")
            .insert_header(staff),
    )
    .await;
    assert_eq!((status, body), (200, json!({ "line": 2, "minutes": [12] })));
    let (status, body) = call(test::TestRequest::get().uri("/lines/by_name/South")).await;
    assert_eq!((status, body), (200, json!(2)));
    let (status, body) = call(
        test::TestRequest::post()
            .uri("/payments/webhook")
            .set_json(json!({ "reference": "R3", "amount": 2 })),
    )
    .await;
    assert_eq!((status, body), (200, json!({ "received": "R3 2" })));
}

#[test]
fn the_document_describes_views_and_endpoints() {
    let document = app().openapi();
    let tags = document["tags"].as_array().unwrap();
    assert!(tags.contains(&json!({
        "name": "dashboard",
        "x-displayName": "Dashboard",
        "description": "The railway's figures, for the dashboard.\n\nWhat the controllers watch."
    })));
    assert!(tags.contains(&json!({
        "name": "payments/webhook",
        "x-displayName": "Payment webhook",
        "description": "The payments' provider calls this when a payment succeeds."
    })));
    let paths = &document["paths"];
    let summary = &paths["/dashboard"]["get"];
    assert_eq!(summary["operationId"], "dashboard_summary");
    assert_eq!(summary["summary"], "Today's figures: lines and delays");
    assert_eq!(summary["tags"], json!(["dashboard"]));
    assert_eq!(summary["x-allowed"], json!(["staff", "authenticated"]));
    assert_eq!(summary["security"], json!([{ "bearer": [] }]));
    assert_eq!(
        summary["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Summary"
    );
    // The cache's parameter on a kept read.
    assert!(
        summary["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "no_cache"),
        "{summary}"
    );
    let refresh = &paths["/dashboard"]["post"];
    assert_eq!(refresh["x-allowed"], json!(["staff"]));
    assert!(refresh["responses"]["202"].is_object(), "{refresh}");
    assert_eq!(
        refresh["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/RefreshRequest"
    );
    let line = &paths["/dashboard/lines/{line}"]["get"];
    let parameters = line["parameters"].as_array().unwrap();
    assert_eq!(
        parameters[0],
        json!({
            "name": "line", "in": "path", "required": true,
            "schema": { "type": "integer", "x-resource": "/lines" },
        })
    );
    assert!(
        parameters
            .iter()
            .any(|p| p["name"] == "most" && p["in"] == "query")
    );
    // Declared by the view and read by the action's `#[parameters]`: once.
    let at_least = parameters.iter().filter(|p| p["name"] == "at_least");
    assert_eq!(at_least.count(), 1, "{line}");
    assert!(line["responses"]["404"].is_object());
    let hook = &paths["/payments/webhook"]["post"];
    assert_eq!(hook["operationId"], "payments_webhook_payment_webhook");
    assert_eq!(hook["x-allowed"], json!(["anyone"]));
    assert_eq!(hook["security"], Value::Null);
    assert_eq!(
        paths["/names/{line}"]["get"]["x-allowed"],
        json!(["authenticated"])
    );
    assert_eq!(
        paths["/lines/by_name/{name}"]["get"]["parameters"][0],
        json!({ "name": "name", "in": "path", "required": true, "schema": { "type": "string" } })
    );
}

#[test]
fn zeste_routes_lists_them() {
    let routes = zeste::cli::routes(&app());
    for line in [
        "  /dashboard                               GET POST",
        "  /dashboard/lines/{line}                  GET",
        "  /payments/webhook                        POST",
        "  /lines/by_name/{name}                    GET",
        "  /names/{line}                            GET",
    ] {
        assert!(routes.contains(line), "{line}\n---\n{routes}");
    }
}

/// Another view at a path the dashboard has.
#[derive(View)]
#[view(path = "dashboard")]
#[rule(staff)]
pub struct Twice;

#[actions]
impl Twice {
    /// The same path and method as the dashboard's summary.
    #[action(GET, path = "")]
    pub async fn again(_ctx: &Ctx) -> Result<i64, ApiError> {
        Ok(0)
    }

    /// The same shape as its line's, its segment named otherwise.
    #[action(GET, path = "lines/{id}")]
    pub async fn other(_ctx: &Ctx, #[path] id: i64) -> Result<i64, ApiError> {
        Ok(id)
    }
}

#[test]
fn zeste_check_finds_paths_taken_twice() {
    assert!(
        app().route_problems().is_empty(),
        "{:?}",
        app().route_problems()
    );
    let app = app().view::<Twice>().endpoint(payment_webhook);
    let problems = app.route_problems();
    assert_eq!(
        problems,
        [
            "GET /dashboard is served twice: by the view `dashboard` (summary) and by the view \
             `dashboard` (again)",
            "/dashboard/lines/{line} (the view `dashboard` (line)) and /dashboard/lines/{id} \
             (the view `dashboard` (other)) are one path whose segments are named two ways: \
             axum refuses it; give each segment one name",
            "POST /payments/webhook is served twice: by the endpoint `payments/webhook` \
             (payment_webhook) and by the endpoint `payments/webhook` (payment_webhook)",
        ]
    );
    let checked = zeste::testing::problems(&app);
    assert!(
        checked.iter().any(|p| p.contains("is served twice")),
        "{checked:?}"
    );
}
