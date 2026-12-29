//! The OpenAPI document of the railway: written by the derives, frozen
//! here.

use serde_json::json;

#[test]
fn the_document_says_what_the_resources_serve() {
    let document = sample::app().openapi();
    insta::assert_snapshot!("openapi", serde_json::to_string_pretty(&document).unwrap());

    // The routes the adapters serve, no more.
    // In the order the resources declare them; compared sorted.
    let mut paths: Vec<&String> = document["paths"].as_object().unwrap().keys().collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            // zeste-auth's routes: its plugin describes them.
            "/auth/activate",
            "/auth/activate/process",
            "/auth/code",
            "/auth/code/token",
            "/auth/email/confirm",
            "/auth/logout",
            "/auth/logout/all",
            "/auth/me",
            "/auth/password",
            "/auth/pwreset",
            "/auth/pwreset/process",
            "/auth/register",
            "/auth/token",
            "/auth/token/refresh",
            // A view: two methods on its own path, a segment.
            "/dashboard",
            "/dashboard/stations/{station}",
            "/granted_lines",
            "/granted_lines/{id}",
            "/images",
            "/images/{id}",
            "/journeys",
            "/journeys/{id}",
            "/journeys/{id}/delay",
            "/journeys/{id}/live",
            "/journeys/{id}/rooms",
            // The reservations of a journey: a nested form.
            "/journeys/{journey}/reservations",
            "/journeys/{journey}/reservations/{id}",
            "/journeys/{journey}/reservations/{id}/cancel",
            "/journeys/{journey}/reservations/{id}/scans",
            "/journeys/{journey}/reservations/{id}/scans/{name}",
            "/journeys/{journey}/reservations/{id}/ticket",
            // A resource with behaviours: their actions are its own.
            "/lines",
            "/lines/editable",
            "/lines/get_flags",
            "/lines/{id}",
            "/lines/{id}/add_flag",
            "/lines/{id}/add_image",
            "/lines/{id}/get_image",
            "/lines/{id}/get_logo",
            "/lines/{id}/remove_flag",
            "/lines/{id}/remove_image",
            "/lines/{id}/set_logo",
            "/lines/{id}/unset_logo",
            "/lines/{id}/update_image",
            "/lines/{id}/update_logo",
            // Keyed by a UUID, by a code.
            "/notes",
            "/notes/{id}",
            // Under a note, its key a prefixed UUID.
            "/notes/{note}/replies",
            "/notes/{note}/replies/{id}",
            "/operators",
            "/operators/{id}",
            "/regions",
            "/regions/{id}",
            // The stations of a region (a named form, `in_region`), and
            // the notes under it: two levels.
            "/regions/{region}/stations",
            "/regions/{region}/stations/by_code/{code}",
            "/regions/{region}/stations/clock",
            "/regions/{region}/stations/count",
            "/regions/{region}/stations/geojson",
            "/regions/{region}/stations/similar",
            "/regions/{region}/stations/{id}",
            "/regions/{region}/stations/{id}/count",
            "/regions/{region}/stations/{station}/notes",
            "/regions/{region}/stations/{station}/notes/{id}",
            "/replies",
            "/replies/{id}",
            "/reservations",
            "/reservations/{id}",
            "/reservations/{id}/cancel",
            "/reservations/{id}/scans",
            "/reservations/{id}/scans/{name}",
            "/reservations/{id}/ticket",
            // An endpoint.
            "/signals/departed",
            "/stations",
            "/stations/by_code/{code}",
            "/stations/clock",
            "/stations/count",
            "/stations/geojson",
            "/stations/similar",
            "/stations/{id}",
            "/stations/{id}/count",
            "/stations/{station}/notes",
            "/stations/{station}/notes/{id}",
            "/trains",
            "/trains/{id}",
            // Wagons: under their train only (`flat = false`).
            "/trains/{train}/wagons",
            "/trains/{train}/wagons/{id}"
        ]
    );
    // The doc comments: a resource's (its tag), a field's, the model's for
    // a field without one, a filter's, an action's.
    let tag = document["tags"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "stations")
        .unwrap();
    assert!(
        tag["description"]
            .as_str()
            .unwrap()
            .starts_with("Everyone can read the stations")
    );
    let station = &document["components"]["schemas"]["StationOut"]["properties"];
    assert!(
        station["manager_name"]["description"]
            .as_str()
            .unwrap()
            .starts_with("The manager's user name; absent for a station without a manager.")
    );
    // A field `fields = all` generated: the model's doc.
    assert_eq!(
        station["position"]["description"],
        "Where it is: a PostGIS point."
    );
    assert_eq!(
        station["status"]["description"],
        "`open` or `closed`.\n\nAlways sent."
    );
    let region = document["paths"]["/stations"]["get"]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "region")
        .unwrap()
        .clone();
    assert_eq!(
        region["description"],
        "Stations of a region, or of any region below it."
    );
    let rooms = &document["paths"]["/journeys/{id}/rooms"]["get"];
    assert_eq!(rooms["summary"], "What each wagon of the journey has left");
    assert_eq!(
        document["paths"]["/lines/{id}/add_flag"]["post"]["summary"],
        "Adds flags to the object"
    );
    // A read can be exported: its formats and the resource's exports.
    let stations = &document["paths"]["/stations"]["get"];
    let parameter = |name: &str| {
        stations["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(
        parameter("format")["schema"]["enum"],
        json!(["xlsx", "csv"])
    );
    assert_eq!(
        parameter("export")["schema"]["enum"],
        json!(["stations", "short"])
    );
    assert!(stations["responses"]["200"]["content"]["text/csv; charset=utf-8"].is_object());
    // An action that changes an image of the gallery is a PATCH.
    let lines = &document["paths"];
    assert!(lines["/lines/{id}/update_image"]["patch"].is_object());
    assert!(lines["/lines/{id}/get_image"]["get"].is_object());
    // Reading stations is open; writing them is not.
    let stations = &document["paths"]["/stations"];
    assert_eq!(stations["get"]["security"], json!(null));
    assert_eq!(stations["post"]["security"], json!([{ "bearer": [] }]));
    assert_eq!(stations["post"]["x-allowed"], json!(["superuser", "staff"]));
    // An input says what it requires and what it accepts.
    let input = &document["components"]["schemas"]["StationIn"];
    assert_eq!(input["required"], json!(["code", "name", "city", "region"]));
    assert_eq!(input["properties"]["code"]["maxLength"], json!(8));
    assert_eq!(input["properties"]["platforms"]["maximum"], json!(50));
    assert_eq!(
        input["properties"]["status"]["enum"],
        json!(["open", "closed"])
    );
    // A typed action parameter is a parameter of its route.
    let rooms = &document["paths"]["/journeys/{id}/rooms"]["get"];
    let names: Vec<&str> = rooms["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["id", "kind", "free_only"]);
    // Who may call an operation is what the rules say: only a superuser
    // changes a reservation.
    assert_eq!(
        document["paths"]["/reservations/{id}"]["patch"]["x-allowed"],
        json!(["superuser"])
    );
    assert_eq!(
        document["paths"]["/reservations/{id}/cancel"]["post"]["x-allowed"],
        json!(["superuser", "staff", "authenticated"])
    );
}

/// The operations of a document, as `METHOD /path`, sorted.
fn operations(document: &serde_json::Value) -> Vec<String> {
    let mut out: Vec<String> = document["paths"]
        .as_object()
        .unwrap()
        .iter()
        .flat_map(|(path, item)| {
            item.as_object()
                .unwrap()
                .keys()
                .map(move |method| format!("{} {path}", method.to_uppercase()))
        })
        .collect();
    out.sort();
    out
}

/// A user of the sample's seed, as its authenticator makes them.
fn user(staff: bool, superuser: bool, groups: &[&str]) -> zeste::api::Identity {
    zeste::api::Identity {
        id: 9.into(),
        is_staff: staff,
        is_superuser: superuser,
        groups: groups.iter().map(|g| (*g).to_owned()).collect(),
        group_ids: Default::default(),
        ..Default::default()
    }
}

#[test]
fn each_user_is_served_the_operations_the_rules_let_them_call() {
    let documents = sample::app().documents();
    let alice = user(false, false, &[]);
    let bob = user(false, false, &["drivers", "shippers"]);
    let sam = user(true, false, &[]);
    let root = user(true, true, &[]);
    let anonymous = documents.for_user(None);
    let (signed_in, driver) = (
        documents.for_user(Some(&alice)),
        documents.for_user(Some(&bob)),
    );
    let (staff, superuser) = (
        documents.for_user(Some(&sam)),
        documents.for_user(Some(&root)),
    );
    let counts: Vec<usize> = [&anonymous, &signed_in, &driver, &staff, &superuser]
        .iter()
        .map(|document| operations(document).len())
        .collect();
    let all = operations(documents.full()).len();
    assert_eq!(counts, [73, 101, 102, 145, 149]);
    // The superuser: every operation, since every resource's rules let a
    // superuser in. Not by a privilege of zeste's: a resource whose rules
    // say no `superuser` is left out of theirs too.
    assert_eq!(all, 149);

    // Anyone: the reads that are open, and signing in; no bearer to send.
    let open = operations(&anonymous);
    assert!(open.contains(&"GET /stations".to_owned()));
    assert!(open.contains(&"POST /auth/token".to_owned()));
    assert!(open.contains(&"POST /auth/logout".to_owned()));
    // Signing up, activating, confirming an address: anyone's.
    for operation in [
        "POST /auth/register",
        "POST /auth/activate/process",
        "POST /auth/email/confirm",
    ] {
        assert!(open.contains(&operation.to_owned()), "{operation}");
    }
    // Who am I, changing one's password, signing out everywhere: a
    // signed-in user's.
    assert!(!open.contains(&"GET /auth/me".to_owned()));
    for operation in [
        "GET /auth/me",
        "PATCH /auth/me",
        "POST /auth/password",
        "POST /auth/logout/all",
    ] {
        assert!(
            operations(&documents.for_user(Some(&alice))).contains(&operation.to_owned()),
            "{operation}"
        );
    }
    assert!(!open.contains(&"POST /stations".to_owned()));
    assert!(!open.contains(&"GET /trains".to_owned()));
    assert!(anonymous["components"]["securitySchemes"].is_null());
    // Neither its operations nor its schemas say what the closed ones are.
    let schemas = anonymous["components"]["schemas"].as_object().unwrap();
    assert!(!schemas.contains_key("TrainOut"));
    assert!(!schemas.contains_key("StationIn"));
    // A tag and a group with nothing left are left out.
    let groups: Vec<&str> = anonymous["x-tagGroups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["name"].as_str().unwrap())
        .collect();
    assert_eq!(groups, ["The network", "The timetable", "Signing in"]);
    assert!(
        !anonymous["tags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "trains")
    );

    // A signed-in user: the trains, their reservations; a driver, the
    // journeys' delay too (`group("drivers")`).
    assert!(operations(&signed_in).contains(&"GET /trains".to_owned()));
    assert!(!operations(&signed_in).contains(&"POST /journeys/{id}/delay".to_owned()));
    assert!(operations(&driver).contains(&"POST /journeys/{id}/delay".to_owned()));
    assert_eq!(
        signed_in["components"]["securitySchemes"]["bearer"]["scheme"],
        "bearer"
    );

    // The staff writes; only a superuser changes a reservation (its
    // rules let no one else), so the superuser sees two more.
    assert!(operations(&staff).contains(&"POST /stations".to_owned()));
    assert!(!operations(&staff).contains(&"PATCH /reservations/{id}".to_owned()));
    assert!(operations(&superuser).contains(&"PATCH /reservations/{id}".to_owned()));
}

#[test]
fn each_user_is_served_the_fields_they_may_read() {
    let documents = sample::app().documents();
    let alice = user(false, false, &[]);
    let sam = user(true, false, &[]);
    let wagon = |document: &serde_json::Value| -> Vec<String> {
        document["components"]["schemas"]["WagonOut"]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    // `readable(staff)`: the wagon's train, wherever the wagon goes out.
    assert_eq!(
        wagon(&documents.for_user(Some(&alice))),
        ["id", "position", "kind", "capacity"]
    );
    assert_eq!(
        wagon(&documents.for_user(Some(&sam))),
        ["id", "train", "position", "kind", "capacity"]
    );
    assert!(wagon(documents.full()).contains(&"train".to_owned()));

    // The `Own` mode hides `booked_by`: a user's reservations are a copy
    // of the output without it; the staff's mode hides nothing.
    let own = documents.for_user(Some(&alice));
    let list = &own["paths"]["/reservations"]["get"]["responses"]["200"]["content"]["application/json"]
        ["schema"]["$ref"];
    assert_eq!(
        list,
        "#/components/schemas/CursorNav_page_of_ReservationOut_without_booked_by"
    );
    let copy = &own["components"]["schemas"]["ReservationOut_without_booked_by"];
    assert!(copy["properties"]["booked_by"].is_null());
    assert!(copy["properties"]["code"].is_object());
    let full = documents.for_user(Some(&sam));
    let list = &full["paths"]["/reservations"]["get"]["responses"]["200"]["content"]["application/json"]
        ["schema"]["$ref"];
    assert_eq!(
        list,
        "#/components/schemas/CursorNav_page_of_ReservationOut"
    );
    assert!(full["components"]["schemas"]["ReservationOut"]["properties"]["booked_by"].is_object());
    // zeste's marks are in no document it writes.
    for document in [documents.full().clone(), own, full] {
        let text = document.to_string();
        assert!(!text.contains("x-zeste"), "a mark left");
    }
}

#[test]
fn a_domain_has_a_document_of_its_own() {
    let documents = sample::app().documents();
    let names: Vec<(&str, &str)> = documents.domains();
    assert_eq!(
        names,
        [
            ("network", "The network"),
            ("fleet", "The fleet"),
            ("timetable", "The timetable"),
            ("booking", "Booking"),
            ("auth", "Signing in"),
        ]
    );
    let booking = documents.domain("booking").unwrap();
    assert_eq!(booking["info"]["title"], "The railway: Booking");
    let paths: Vec<&String> = booking["paths"].as_object().unwrap().keys().collect();
    assert_eq!(
        paths,
        [
            "/reservations",
            "/reservations/{id}",
            "/reservations/{id}/cancel",
            "/reservations/{id}/ticket",
            "/reservations/{id}/scans/{name}",
            "/reservations/{id}/scans",
            "/journeys/{journey}/reservations",
            "/journeys/{journey}/reservations/{id}",
            "/journeys/{journey}/reservations/{id}/cancel",
            "/journeys/{journey}/reservations/{id}/ticket",
            "/journeys/{journey}/reservations/{id}/scans/{name}",
            "/journeys/{journey}/reservations/{id}/scans",
        ]
    );
    // What its operations use, from other domains too: a reservation
    // nests its journey (timetable's) and its passenger.
    let schemas = booking["components"]["schemas"].as_object().unwrap();
    assert!(schemas.contains_key("ReservationOut"));
    assert!(schemas.contains_key("JourneyOut") || schemas.keys().any(|k| k.starts_with("Journey")));
    assert!(!schemas.contains_key("TrainOut"));
    assert!(!schemas.contains_key("StationIn"));
    assert!(documents.domain("nope").is_none());
    // As anyone sees it: nothing, and still a document.
    let closed = documents.domain_for_user("booking", None).unwrap();
    assert!(closed["paths"].as_object().unwrap().is_empty());
}
