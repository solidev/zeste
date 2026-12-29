//! What a form serves: each of its routes, a resource under two parents, a
//! named chain two levels deep, a parent the user may not see, the parent's
//! key on a write, actions, pages, filters and exports under a form.

use super::*;

#[tokio::test]
async fn each_route_of_a_form() {
    let app = app();
    let Some(db) = database(&app, "nest_routes").await else {
        return;
    };
    let client = Client::new(&app, &db);
    // The list: the station's notes only.
    let list = client.get("/stations/st_1/notes").await;
    assert_eq!(ids(&list.json()), [1, 2]);
    // An object of the station; one of another station is not found, by
    // every operation.
    let note = client.get("/stations/st_1/notes/2").await;
    assert_eq!(note.json()["text"], "rainy");
    for (method, path) in [
        ("GET", "/stations/st_1/notes/3"),
        ("PUT", "/stations/st_1/notes/3"),
        ("PATCH", "/stations/st_1/notes/3"),
        ("DELETE", "/stations/st_1/notes/3"),
        ("GET", "/stations/st_1/notes/3/shout"),
    ] {
        let answer = client
            .request(method, path)
            .json(&json!({ "text": "x" }))
            .unchecked()
            .await;
        assert_eq!(answer.status(), 404, "{method} {path}");
    }
    // A creation under the station.
    let created = client
        .post("/stations/st_2/notes")
        .json(&json!({ "text": "foggy" }))
        .await;
    created.assert_status(201);
    assert_eq!(created.json()["station"], "st_2");
    let id = created.json()["id"].as_i64().unwrap();
    // A change, whole and partial, and a deletion.
    let path = format!("/stations/st_2/notes/{id}");
    let put = client.put(&path).json(&json!({ "text": "misty" })).await;
    assert_eq!(
        (put.status(), put.json()["text"].clone()),
        (200, json!("misty"))
    );
    let patch = client.patch(&path).json(&json!({ "text": "clear" })).await;
    assert_eq!(patch.json()["text"], "clear");
    client.delete(&path).await.assert_status(204);
    client.get(&path).unchecked().await.assert_status(404);
    // A parent that does not exist, or a key that cannot be one.
    for path in [
        "/stations/st_99/notes",
        "/stations/12/notes",
        "/stations/st_x/notes",
    ] {
        let answer = client.get(path).unchecked().await;
        assert_eq!(answer.status(), 404, "{path}");
    }
}

#[tokio::test]
async fn a_resource_under_two_parents() {
    let app = app();
    let Some(db) = database(&app, "nest_two").await else {
        return;
    };
    let client = Client::new(&app, &db);
    let all = |answer: &Value| -> Vec<i64> {
        let mut out = ids(answer);
        out.sort_unstable();
        out
    };
    let by_journey = client.get("/journeys/1/reservations?page_size=10").await;
    assert_eq!(all(&by_journey.json()), [1, 2, 3, 5]);
    let by_passenger = client.get("/passengers/1/reservations?page_size=10").await;
    assert_eq!(all(&by_passenger.json()), [1, 4, 5]);
    // Each form its own parent: a reservation of another passenger, of
    // another journey.
    client
        .get("/passengers/2/reservations/1")
        .unchecked()
        .await
        .assert_status(404);
    client
        .get("/journeys/2/reservations/1")
        .unchecked()
        .await
        .assert_status(404);
    client
        .get("/passengers/1/reservations/4")
        .await
        .assert_status(200);
    // A creation under a passenger: the journey from the body, the
    // passenger from the URL.
    let created = client
        .post("/passengers/2/reservations")
        .json(&json!({ "journey": 2, "seat": "2B" }))
        .await;
    created.assert_status(201);
    assert_eq!(
        (
            created.json()["journey"].clone(),
            created.json()["passenger"].clone()
        ),
        (json!(2), json!(2))
    );
    // The flat routes are kept.
    let flat = client.get("/reservations?page_size=10").await;
    assert_eq!(flat.json()["results"].as_array().unwrap().len(), 6);
}

#[tokio::test]
async fn a_named_chain_two_levels_deep() {
    let app = app();
    let Some(db) = database(&app, "nest_chain").await else {
        return;
    };
    let client = Client::new(&app, &db);
    // The form `in_region` of stations, and notes under it.
    let stations = client.get("/regions/1/stations").await;
    assert_eq!(stations.json()["results"][1]["id"], "st_2");
    assert_eq!(stations.json()["results"].as_array().unwrap().len(), 2);
    let notes = client.get("/regions/1/stations/st_1/notes").await;
    assert_eq!(ids(&notes.json()), [1, 2]);
    client
        .get("/regions/1/stations/st_1/notes/1/shout")
        .await
        .assert_status(200);
    // A station of another region: the station is checked inside its
    // region.
    for path in [
        "/regions/1/stations/st_3",
        "/regions/1/stations/st_3/notes",
        "/regions/1/stations/st_3/notes/4",
        "/regions/2/stations/st_1/notes",
    ] {
        let answer = client.get(path).as_identity(staff()).unchecked().await;
        assert_eq!(answer.status(), 404, "{path}");
    }
    // A note of another station of the region.
    client
        .get("/regions/1/stations/st_1/notes/3")
        .unchecked()
        .await
        .assert_status(404);
    // A creation two levels deep.
    let created = client
        .post("/regions/1/stations/st_2/notes")
        .json(&json!({ "text": "breezy" }))
        .await;
    assert_eq!(created.json()["station"], "st_2");
}

#[tokio::test]
async fn a_parent_the_user_may_not_see_is_not_found_at_each_level() {
    let app = app();
    let Some(db) = database(&app, "nest_unseen").await else {
        return;
    };
    let client = Client::new(&app, &db);
    // A hidden region (the first level): anonymous, a 404 on every route
    // below it; staff sees it.
    for path in [
        "/regions/2/stations",
        "/regions/2/stations/st_3",
        "/regions/2/stations/st_3/notes",
        "/regions/2/stations/st_3/notes/4",
        "/regions/2/stations/st_3/notes/4/shout",
        "/regions/2/stations/st_3/notes/count",
    ] {
        let anonymous = client.get(path).unchecked().await;
        assert_eq!(anonymous.status(), 404, "{path}");
        let seen = client.get(path).as_identity(staff()).await;
        assert_eq!(seen.status(), 200, "{path}");
    }
    let refused = client
        .post("/regions/2/stations/st_3/notes")
        .json(&json!({ "text": "x" }))
        .unchecked()
        .await;
    assert_eq!(refused.status(), 404);
    // The resource's rules answer first, whatever the parent: a 401 for
    // an anonymous request, then the parent's 404.
    for path in ["/stations/st_1/private", "/stations/st_99/private"] {
        let anonymous = client.get(path).unchecked().await;
        assert_eq!(anonymous.status(), 401, "{path}");
    }
    let signed_in = Identity {
        id: 2.into(),
        ..Default::default()
    };
    let seen = client
        .get("/stations/st_1/private")
        .as_identity(signed_in.clone())
        .await;
    assert_eq!(ids(&seen.json()), [1, 2]);
    let missing = client
        .get("/stations/st_99/private")
        .as_identity(signed_in)
        .unchecked()
        .await;
    assert_eq!(missing.status(), 404);
    // A hidden station (the second level), in a region the user sees.
    for path in [
        "/regions/1/stations/st_4/notes",
        "/stations/st_4/notes",
        "/stations/st_4/notes/5",
    ] {
        let anonymous = client.get(path).unchecked().await;
        assert_eq!(anonymous.status(), 404, "{path}");
        let seen = client.get(path).as_identity(staff()).await;
        assert_eq!(seen.status(), 200, "{path}");
    }
}

#[tokio::test]
async fn the_parent_of_a_write_is_the_urls() {
    let app = app();
    let Some(db) = database(&app, "nest_writes").await else {
        return;
    };
    let client = Client::new(&app, &db);
    // Absent, null, another station: the URL's, whatever the body says.
    for body in [
        json!({ "text": "a" }),
        json!({ "text": "b", "station": null }),
        json!({ "text": "c", "station": "st_2" }),
    ] {
        let created = client.post("/stations/st_1/notes").json(&body).await;
        created.assert_status(201);
        assert_eq!(created.json()["station"], "st_1", "{body}");
    }
    // A change: whole and partial, the station said or not.
    for (method, body) in [
        ("PUT", json!({ "text": "d" })),
        ("PUT", json!({ "text": "e", "station": "st_2" })),
        ("PATCH", json!({ "station": null })),
        ("PATCH", json!({ "station": "st_3", "text": "f" })),
    ] {
        let changed = client
            .request(method, "/stations/st_1/notes/1")
            .json(&body)
            .await;
        changed.assert_status(200);
        assert_eq!(changed.json()["station"], "st_1", "{method} {body}");
    }
    // On the flat routes, the body says it, and must.
    let flat = client
        .post("/notes")
        .json(&json!({ "text": "g", "station": "st_2" }))
        .await;
    assert_eq!(flat.json()["station"], "st_2");
    let missing = client
        .post("/notes")
        .json(&json!({ "text": "h" }))
        .unchecked()
        .await;
    assert_eq!(missing.status(), 400);
    // An input without the parent's field: the URL's set on the insert.
    let wagon = client
        .post("/trains/2/wagons")
        .json(&json!({ "position": 2 }))
        .await;
    wagon.assert_status(201);
    let trains: Vec<Wagon> = db
        .all(&Query::<Wagon>::new().filter(Wagon::id().gt(WagonId::new(100))))
        .await
        .unwrap();
    assert_eq!(trains.len(), 1);
    assert_eq!(trains[0].train_id, TrainId::new(2));
}

#[tokio::test]
async fn actions_pages_filters_and_exports_under_a_form() {
    let app = app();
    let Some(db) = database(&app, "nest_lists").await else {
        return;
    };
    let client = Client::new(&app, &db);
    // The list's action reads the list's rows: the station's.
    let count = client.get("/stations/st_1/notes/count").await;
    assert_eq!(count.json(), json!(2));
    let count = client.get("/stations/st_1/notes/count?search=wind").await;
    assert_eq!(count.json(), json!(1));
    let shout = client.get("/stations/st_1/notes/1/shout").await;
    assert_eq!(shout.json(), json!("WINDY"));
    // A page, its count; filters, search and ordering on the parent's
    // filter.
    let page = client.get("/stations/st_1/notes?page_size=1").await;
    assert_eq!(page.json()["nav"]["count"], 2);
    assert_eq!(ids(&page.json()), [1]);
    let filtered = client.get("/stations/st_1/notes?text=rainy").await;
    assert_eq!(ids(&filtered.json()), [2]);
    let other = client.get("/stations/st_1/notes?text=sunny").await;
    assert_eq!(ids(&other.json()), Vec::<i64>::new());
    let searched = client.get("/stations/st_1/notes?search=wind").await;
    assert_eq!(ids(&searched.json()), [1]);
    let ordered = client.get("/stations/st_1/notes?ordering=text").await;
    assert_eq!(ids(&ordered.json()), [2, 1]);
    // A cursor under a form: its pages follow the parent's rows.
    let first = client.get("/journeys/1/reservations").await;
    assert_eq!(ids(&first.json()), [1, 2]);
    let next = first.json()["nav"]["next"].as_str().unwrap().to_owned();
    let second = client
        .get(&format!("/journeys/1/reservations?cursor={next}"))
        .await;
    assert_eq!(ids(&second.json()), [3, 5]);
    // An export: the parent's rows only.
    let csv = client
        .get("/stations/st_1/notes?format=csv")
        .unchecked()
        .await;
    assert_eq!(csv.status(), 200);
    let text = csv.text();
    assert!(text.contains("windy") && text.contains("rainy"), "{text}");
    assert!(!text.contains("sunny"), "{text}");
    let one = client
        .get("/stations/st_1/notes/3?format=csv")
        .unchecked()
        .await;
    assert_eq!(one.status(), 404);
}
