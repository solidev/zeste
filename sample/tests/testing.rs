//! The tests' tools on the railway (`zeste::testing`): the client and its
//! typed calls, users, the statements counted, the answers held to the
//! OpenAPI document, a schema of a test's own. The book's "Testing" quotes
//! them.

use sample::api::booking::reservations::ReservationResource;
use sample::api::network::stations::StationResource;
use sample::api::timetable::journeys::JourneyResource;
use sample::api::timetable::signals::departed;
use sample::ops::booking::Room;
use serde_json::json;
use zeste::api::Identity;
use zeste::testing::Test;

// ANCHOR: client
/// A request, its answer, the user it is sent as.
#[zeste::test(seed = "../seed.sql")]
async fn a_member_books_a_seat(t: Test) {
    let carol = t.user("carol2").await;
    let client = t.client().as_user(&carol);

    let booked = client
        .post("/reservations")
        .json(&json!({ "journey": 1, "wagon": 1, "passenger": "00000000-0000-7000-8000-000000000103", "seat": 3 }))
        .await;
    let booked = booked.assert_status(201).json();
    assert_eq!(booked["status"], "booked");

    // Anonymous, the same request is refused.
    t.client().get("/reservations").await.assert_status(401);
}
// ANCHOR_END: client

// ANCHOR: typed
/// The answers read back as the resources' outputs.
#[zeste::test(seed = "../seed.sql")]
async fn typed_calls(t: Test) {
    let client = t.client();

    // GET /stations/3, read as a `StationOut`.
    let brest = client.retrieve::<StationResource>(3).await;
    assert_eq!(brest.city.as_deref(), Some("Brest"));
    // A field not asked for is `None`: not sent.
    assert!(brest.region_details.is_none());

    // GET /stations?city=Rennes: a page of them.
    let page = client
        .list::<StationResource>()
        .filter("city", "Rennes")
        .await;
    assert_eq!(page.count(), Some(1));
    assert_eq!(page.results[0].code.as_deref(), Some("REN"));
}
// ANCHOR_END: typed

// ANCHOR: actions
/// Actions by their names, a view's segment, an endpoint.
#[zeste::test(seed = "../seed.sql")]
async fn actions_and_endpoints(t: Test) {
    let staff = t.client().token("staff-token");

    // GET /journeys/1/rooms?kind=seats: the name checked when the test
    // compiles, as a rule's.
    let rooms = staff
        .action(zeste::action!(JourneyResource, "rooms"))
        .on(1)
        .request()
        .param("kind", "seats")
        .await;
    let rooms: Vec<Room> = rooms.assert_status(200).json_as();
    assert_eq!(rooms[0].kind, "seats");

    // GET /stations/by_code/PAR: a segment of the action's path.
    let paris = staff
        .action::<StationResource>("by_code")
        .segment("code", "PAR")
        .send()
        .await;
    assert_eq!(
        paris.assert_status(200).json()["name"],
        "Paris Montparnasse"
    );

    // POST /signals/departed: an endpoint, by its function.
    let running = staff
        .endpoint(departed)
        .json(&json!({ "journey": "J100" }))
        .await;
    assert_eq!(running.assert_status(200).json()["status"], "running");
}
// ANCHOR_END: actions

/// A detail action of another resource, by its name checked when called.
#[zeste::test(seed = "../seed.sql")]
async fn an_action_by_its_name(t: Test) {
    let carol = t.client().token("carol-token");
    let booked = carol
        .create::<ReservationResource>(
            &json!({ "journey": 1, "wagon": 1, "passenger": "00000000-0000-7000-8000-000000000103", "seat": 4 }),
        )
        .await;
    let cancelled = carol
        .action::<ReservationResource>("cancel")
        .on(booked.id.unwrap())
        .send()
        .await;
    assert_eq!(cancelled.assert_status(200).json()["status"], "cancelled");
    // Again: a 409, which the action declares (`answers(409)`), so the
    // client holds it to the document without `.unchecked()`.
    let again = carol
        .action::<ReservationResource>("cancel")
        .on(booked.id.unwrap())
        .send()
        .await;
    assert_eq!(
        again.assert_status(409).json()["detail"],
        "The reservation is already cancelled."
    );
}

// ANCHOR: throttle
/// Throttling, off in a test unless it asks: a reservation's cancel is
/// ten a minute per user, then a 429 says when to come back.
#[zeste::test(seed = "../seed.sql")]
async fn cancels_are_throttled(t: Test) {
    let carol = t.client().token("carol-token");
    let booked = carol
        .create::<ReservationResource>(
            &json!({ "journey": 1, "wagon": 1, "passenger": "00000000-0000-7000-8000-000000000103", "seat": 4 }),
        )
        .await;
    let cancel = || {
        carol
            .action::<ReservationResource>("cancel")
            .on(booked.id.unwrap())
            .send()
    };
    // Off: as many as the test likes (cancelled once, then refused).
    for _ in 0..12 {
        assert_ne!(cancel().await.status(), 429);
    }
    t.throttle(true);
    for _ in 0..10 {
        assert_ne!(cancel().await.status(), 429);
    }
    let refused = cancel().await;
    refused.assert_status(429);
    let wait = refused.header("retry-after").unwrap();
    assert_eq!(
        refused.json()["detail"],
        format!("Request was throttled. Expected available in {wait} seconds.")
    );
    // The rest of the API is the application's budget: 1000 a minute.
    carol.get("/reservations").await.assert_status(200);
}
// ANCHOR_END: throttle

// ANCHOR: identity
/// A user who is not in the database: the application's `Authenticate`
/// is not asked.
#[zeste::test(seed = "../seed.sql")]
async fn an_identity_given(t: Test) {
    let driver = Identity {
        id: 4.into(),
        groups: vec!["drivers".to_owned()],
        group_ids: Default::default(),
        ..Identity::default()
    };
    let client = t.client().as_identity(driver);
    client.get("/reservations").await.assert_status(200);
    // Marking the arrived journeys is the staff's.
    client.post("/dashboard").await.assert_status(403);
}
// ANCHOR_END: identity

// ANCHOR: queries
/// What a request costs: its SQL statements, counted.
#[zeste::test(seed = "../seed.sql")]
async fn a_page_and_its_regions_in_three_statements(t: Test) {
    let listed = t
        .queries(t.client().get("/stations?include=region_details"))
        .await;
    // The count, the page, the regions of the whole page.
    listed.assert_count(3);
    listed.value.assert_status(200);
}
// ANCHOR_END: queries

/// A key the type does not read fails the test: here `StationOut` has no
/// `parameters`, which a page has.
#[zeste::test(seed = "../seed.sql")]
#[should_panic(expected = "has no field `parameters`")]
async fn an_unknown_key_is_refused(t: Test) {
    let page = t.client().get("/stations").await;
    let _: sample::api::network::stations::StationOut = page.json_as();
}

/// A wrong action's name, told with those the resource has.
#[zeste::test(seed = "../seed.sql")]
#[should_panic(expected = "`rom` is not an action of")]
async fn an_unknown_action_is_refused(t: Test) {
    let _ = t.client().action::<JourneyResource>("rom");
}

// ANCHOR: schema
/// Writes another connection sees: a schema of the test's own, migrated
/// and seeded for it.
#[zeste::test(schema, seed = "../seed.sql")]
async fn a_commit_is_seen_by_another_connection(t: Test) {
    assert!(!t.db.is_pinned());
    let tx = t.db.begin().await.unwrap();
    tx.db()
        .execute_sql(
            "UPDATE network_station SET name = 'Brest-Ville' WHERE id = 3",
            &[],
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let brest = t.client().retrieve::<StationResource>(3).await;
    assert_eq!(brest.name.as_deref(), Some("Brest-Ville"));
}
// ANCHOR_END: schema

// ANCHOR: document
/// The answers held to the document: one that is not what its operation
/// says fails the test, and `.unchecked()` skips it.
mod the_document {
    use serde_json::Value;
    use zeste::api::openapi::{Components, JsonSchema};
    use zeste::api::{ApiError, Ctx};
    use zeste::testing::Test;

    /// What the view says it answers: a number.
    #[derive(serde::Serialize)]
    pub struct Count(pub String);

    impl JsonSchema for Count {
        fn schema(_: &mut Components) -> Value {
            serde_json::json!({ "type": "integer" })
        }
    }

    /// A count written by hand, that lies.
    #[zeste::endpoint(GET, path = "lies", rule(anyone))]
    pub async fn lies(_ctx: &Ctx) -> Result<Count, ApiError> {
        Ok(Count("three".to_owned()))
    }

    fn app() -> zeste::Application {
        sample::app().endpoint(lies)
    }

    #[zeste::test(seed = "../seed.sql", app = app())]
    #[should_panic(expected = "GET /lies answered 200 not as the OpenAPI document says")]
    async fn an_answer_that_lies_fails(t: Test) {
        t.client().get("/lies").await;
    }

    #[zeste::test(seed = "../seed.sql", app = app())]
    async fn unchecked_it_passes(t: Test) {
        let answer = t.client().get("/lies").unchecked().await;
        assert_eq!(answer.json(), Value::from("three"));
    }
}
// ANCHOR_END: document

// ANCHOR: scope
/// A limited credential (a token made read-only, for some paths): the
/// user's rules apply, and the scope narrows them; a request outside it
/// is a 403 before anything else.
#[zeste::test(seed = "../seed.sql")]
async fn a_scope_narrows_a_credential(t: Test) {
    use std::sync::Arc;
    use zeste::api::scope::Scope;
    let scoped = |scope: Scope| Identity {
        id: 1.into(),
        is_superuser: true,
        scope: Some(Arc::new(scope)),
        ..Identity::default()
    };
    let read_only = t.client().as_identity(scoped(Scope {
        read_only: true,
        ..Scope::default()
    }));
    read_only.get("/stations").await.assert_status(200);
    let created = read_only
        .post("/stations")
        .json(&json!({}))
        .unchecked()
        .await;
    assert_eq!(created.status(), 403);
    let stations_only = t.client().as_identity(scoped(Scope {
        paths: vec!["/stations".into()],
        ..Scope::default()
    }));
    stations_only.get("/stations/3").await.assert_status(200);
    assert_eq!(stations_only.get("/lines").unchecked().await.status(), 403);
}
// ANCHOR_END: scope

// ANCHOR: own_command
/// The application's command line, as its `main` runs it: a command of
/// its own (`Cli::command`), beside the plugins'.
fn cli() -> zeste::cli::Cli {
    zeste::cli::Cli::new(sample::app()).command(
        "stations-count",
        "how many stations: stations-count [--at-least n]",
        async |cmd: zeste::api::CommandInput| {
            let db = cmd.db()?;
            let rows: Vec<(i64,)> = db
                .query_sql("SELECT count(*) FROM network_station", &[])
                .await
                .map_err(|e| e.to_string())?;
            let least: i64 = match cmd.args.as_slice() {
                [flag, n] if flag == "--at-least" => n.parse().map_err(|_| "--at-least n")?,
                _ => 0,
            };
            match rows[0].0 >= least {
                true => Ok(()),
                false => Err(format!("{} stations, fewer than {least}", rows[0].0).into()),
            }
        },
    )
}

/// `t.command(..).cli(&cli())`: the application's own command run on the
/// test's database, its error in words; a plugin's still found.
#[zeste::test(seed = "../seed.sql")]
async fn the_application_s_own_command(t: Test) {
    let cli = cli();
    t.command("stations-count", ["--at-least", "1"])
        .cli(&cli)
        .await
        .unwrap();
    let fewer = t
        .command("stations-count", ["--at-least", "100000"])
        .cli(&cli)
        .await
        .unwrap_err();
    assert!(fewer.ends_with("fewer than 100000"), "{fewer}");
    // A plugin's, through the same command line.
    t.command("auth-clean", Vec::<String>::new())
        .cli(&cli)
        .await
        .unwrap();
}
// ANCHOR_END: own_command

/// Without the command line, the application's own commands are not
/// known: the error says how to give it.
#[zeste::test(seed = "../seed.sql")]
async fn an_own_command_needs_the_command_line(t: Test) {
    let said = t
        .command("stations-count", Vec::<String>::new())
        .await
        .unwrap_err();
    assert!(said.contains(".cli(&app::cli())"), "{said}");
}
