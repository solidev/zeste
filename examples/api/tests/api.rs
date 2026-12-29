//! The railway's API, on PostgreSQL: each test in a transaction rolled
//! back, on `seed.sql`.

use api::models::{RegionId, StationId, TrainId};
use api::stations::{NoteResource, StationResource};
use api::trains::WagonResource;
use serde_json::json;
use zeste::api::openapi::Document;
use zeste::testing::Test;

#[test]
fn the_application_holds_together() {
    zeste::testing::check(&api::app());
}

#[test]
fn the_migrations_build_what_the_models_describe() {
    zeste::testing::check_database(&api::app());
}

/// A document of some resources only, for the client of one screen.
#[test]
fn a_document_of_two_resources() {
    // ANCHOR: document
    let document = Document::new("The stations", "1.0")
        .resource::<StationResource>()
        .resource::<WagonResource>()
        .build();
    // ANCHOR_END: document
    assert!(document["paths"]["/stations"]["get"].is_object());
    assert!(document["paths"]["/trains"].is_null());
}

// ANCHOR: test
#[zeste::test(app = api::app(), seed = "../seed.sql")]
async fn a_member_books_a_seat(t: Test) {
    let alice = t.user("alice").await;
    let client = t.client().as_user(&alice);
    let seat = json!({ "journey": 1, "seat": 12 });
    let booked = client.post("/reservations").json(&seat).await;
    booked.assert_status(201);
    // Booked already.
    let again = client.post("/reservations").json(&seat).await;
    again.assert_status(400);
}
// ANCHOR_END: test

#[zeste::test(app = api::app(), seed = "../seed.sql")]
async fn a_reservation_is_its_users(t: Test) {
    let alice = t.user("alice").await;
    // ANCHOR: client
    let client = t.client().as_user(&alice);
    let answer = client
        .post("/reservations")
        .json(&json!({ "journey": 1, "seat": 3 }))
        .await;
    answer.assert_status(201);
    assert_eq!(answer.json()["status"], "booked");
    // ANCHOR_END: client
    let path = format!("/reservations/{}", answer.json()["id"]);

    let bob = t.user("bob").await;
    let bob = t.client().as_user(&bob);
    bob.get(&path).await.assert_status(404);

    let controller = t.user("carol").groups(["controllers"]).await;
    let controller = t.client().as_user(&controller);
    let read = controller.get(&path).await.assert_status(200).json();
    assert!(read.get("booked_by").is_none(), "{read}");
    // Nor a controller's to cancel: a 404, as for bob.
    controller
        .post(&format!("{path}/cancel"))
        .await
        .assert_status(404);

    // Cancelled: out of the list, still at its address.
    let cancelled = client.post(&format!("{path}/cancel")).await;
    assert_eq!(cancelled.assert_status(200).json()["status"], "cancelled");
    let list = client.get("/reservations").await.json();
    assert_eq!(list["results"], json!([]));
    client.get(&path).await.assert_status(200);
}

#[zeste::test(app = api::app(), seed = "../seed.sql")]
async fn the_stations_are_read(t: Test) {
    let client = t.client();
    let brest = StationId::new(1);
    // ANCHOR: retrieve
    let station = client.retrieve::<StationResource>(brest).await;
    assert_eq!(station.city.as_deref(), Some("Brest"));
    // ANCHOR_END: retrieve

    // ANCHOR: queries
    let listed = t
        .queries(client.get("/stations?include=region_details"))
        .await;
    // The count, the page, the regions of the whole page.
    listed.assert_count(3);
    listed.value.assert_status(200);
    // ANCHOR_END: queries

    let names = async |query: &str| -> Vec<String> {
        let page = client.get(&format!("/stations{query}")).await;
        let page = page.assert_status(200).json();
        let rows = page["results"].as_array().cloned().unwrap_or_default();
        rows.iter()
            .filter_map(|row| row["name"].as_str().map(str::to_owned))
            .collect()
    };
    assert_eq!(names("").await, ["Brest", "Kerhuon", "Rennes"]);
    assert_eq!(names("?with_halts=0").await, ["Brest", "Rennes"]);
    assert_eq!(names("?show=all&in=2").await, ["Granville"]);
    assert_eq!(names("?min_platforms=8&flags=wifi").await, ["Rennes"]);
    assert_eq!(
        names("?awaiting=true&ordering=-name").await,
        ["Rennes", "Brest"]
    );

    let near = client.get("/stations/1?near=-4.4797,48.3882").await.json();
    assert_eq!(near["distance"], 0.0);
    let code = client.get("/stations/by_code/REN").await.json();
    assert_eq!(code["name"], "Rennes");
    let nearest = client.get("/stations/nearest?lng=-4.5&lat=48.4").await;
    assert_eq!(nearest.json()["name"], "Brest");
    let map = client.get("/stations/geojson?search=ren").await.json();
    assert_eq!(map["features"][0]["id"], 2);
    client.get("/stations?format=xlsx").await.assert_status(200);
}

#[zeste::test(app = api::app(), seed = "../seed.sql")]
async fn the_staff_writes_the_stations(t: Test) {
    let staff = t.user("ada").staff().await;
    let client = t.client().as_user(&staff);
    let refused = client
        .post("/stations")
        .json(&json!({ "code": "qui", "name": "Quimper", "city": "Quimper", "region": 9 }))
        .await;
    let refused = refused.assert_status(400).json();
    assert_eq!(refused["code"], json!(["Use upper case."]));
    assert!(refused["region"].is_array(), "{refused}");

    // Only tried: the station's note would go with it.
    let tried = client.delete("/stations/3").await.assert_status(200).json();
    assert_eq!(tried["count"], 2);
    client.get("/stations/3").await.assert_status(200);
    let done = client.delete("/stations/3?doit=really").await;
    done.assert_status(200);
    client.get("/stations/3").await.assert_status(404);
}

#[zeste::test(app = api::app(), seed = "../seed.sql")]
async fn what_is_under_a_parent(t: Test) {
    let staff = t.user("ada").staff().await;
    let client = t.client().as_user(&staff);
    let (region, station, train) = (RegionId::new(1), StationId::new(1), TrainId::new(1));
    // ANCHOR: nested
    let wagons = client.nested(WagonResource::train, train).list().await;
    let note = client
        .nested(NoteResource::in_region_station, (region, station))
        .create(&json!({ "text": "Closed on Sundays" }))
        .await;
    // ANCHOR_END: nested
    assert_eq!(wagons.results.len(), 2);
    assert_eq!(note.station_id, Some(station));
    // Not a station of that region.
    client
        .get("/regions/2/stations/1/notes")
        .await
        .assert_status(404);
}

#[zeste::test(app = api::app(), seed = "../seed.sql")]
async fn the_trains(t: Test) {
    let staff = t.user("ada").staff().await;
    let client = t.client().as_user(&staff);
    // A kind of the old register, kept.
    let trains = client.get("/trains?city=Rennes").await.json();
    assert_eq!(trains["results"][0]["kind"], "parcels");

    let created = client
        .post("/trains")
        .json(&json!({ "number": "te12", "kind": "freight", "station": 1 }))
        .await;
    let created = created.assert_status(201).json();
    assert_eq!(created["number"], "TE12");
    let stopped = client.post("/trains/1/stop").await.json();
    assert_eq!(stopped["flags"], json!(["stopped"]));
    let started = client.post("/trains/1/start").await.json();
    assert_eq!(started["flags"], json!([]));
}

#[zeste::test(app = api::app(), seed = "../seed.sql")]
async fn a_journey_is_late_then_leaves(t: Test) {
    let driver = t.user("dan").groups(["drivers"]).await;
    let driver = t.client().as_user(&driver);
    let late = json!({ "minutes": 20 });
    let said = driver.post("/journeys/2/delay").json(&late).await;
    said.assert_status(201);
    let journey = driver
        .get("/journeys/2?include=delays_details,train_details")
        .await
        .json();
    assert_eq!(journey["late"], 20);
    assert_eq!(journey["train_details"]["number"], "8601");
    let list = t.client().get("/journeys/late").await.json();
    assert_eq!(list["results"].as_array().map(Vec::len), Some(2));

    let board = t.client().get("/board").await.assert_status(200).json();
    assert_eq!(board["results"][0]["destination_details"]["name"], "Rennes");

    let staff = t.user("ada").staff().await;
    let staff = t.client().as_user(&staff);
    let left = json!({ "journey": "J100" });
    let left = staff.post("/signals/departed").json(&left).await;
    assert_eq!(left.assert_status(200).json()["journey"], 1);
    let other = staff.post("/signals/other");
    let other = other.json(&json!({ "kind": "snow", "cm": 3 })).await;
    assert_eq!(other.json()["received"], "snow");
    let board = t.client().get("/board").await.json();
    assert_eq!(board["results"].as_array().map(Vec::len), Some(1));

    let figures = staff.get("/dashboard?days=7").await.json();
    assert_eq!(figures, json!({ "journeys": 2, "delays": 3 }));
    let traffic = staff.get("/dashboard/stations/1").await.json();
    assert_eq!(traffic["departures"], 1);
    t.client().get("/dashboard").await.assert_status(401);
}
