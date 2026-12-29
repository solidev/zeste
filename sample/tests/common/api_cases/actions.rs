//! Actions: their parameters and bodies, over a list's rows, a list's and
//! an object's of one name, a segment of the resource.

use super::*;

pub async fn an_action_reads_its_parameters(_db: &Db, c: &impl Client) {
    // Names by trigram similarity, a misspelt one: the closest first.
    let (status, body) = c.get("/stations/similar?name=Rene").await;
    assert_eq!((status, body), (200, json!(["Rennes"])));
    let (_, body) = c.get("/stations/similar?name=Milan%20Central").await;
    assert_eq!(body, json!(["Milano Centrale"]));
    let (status, body) = c.get("/journeys/1/rooms").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!([
            { "wagon": 1, "position": 1, "kind": "seats", "capacity": 4, "taken": 2, "free": 2 },
            { "wagon": 2, "position": 2, "kind": "seats", "capacity": 2, "taken": 0, "free": 2 },
            { "wagon": 3, "position": 3, "kind": "sleeper", "capacity": 2, "taken": 1, "free": 1 },
        ])
    );
    // Typed parameters of the query string.
    let (_, body) = c.get("/journeys/1/rooms?kind=sleeper").await;
    assert_eq!(body.as_array().unwrap().len(), 1);
    assert_eq!(body[0]["wagon"], json!(3));
    // Freight is counted in kilograms.
    let (_, body) = c.get("/journeys/2/rooms").await;
    assert_eq!(
        body,
        json!([
            { "wagon": 4, "position": 1, "kind": "freight", "capacity": 1000, "taken": 400,
              "free": 600 },
            { "wagon": 5, "position": 2, "kind": "freight", "capacity": 500, "taken": 0,
              "free": 500 },
        ])
    );
    let (status, body) = c.get("/journeys/1/rooms?free_only=perhaps").await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body, json!({ "free_only": ["Enter true or false."] }));
    assert_eq!(c.get("/journeys/99/rooms").await.0, 404);
}

pub async fn an_action_reads_its_body(_db: &Db, c: &impl Client) {
    let delay = |minutes: Value| json!({ "minutes": minutes });
    // The journey, its arrival and its stops move together.
    let (status, body) = c
        .send_as(STAFF, "POST", "/journeys/1/delay", delay(json!(30)))
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["departs_at"], json!("2030-05-01T08:30:00Z"));
    assert_eq!(body["arrives_at"], json!("2030-05-01T12:30:00Z"));
    let (_, body) = c.get("/journeys/1?fields=stops_details").await;
    assert_eq!(
        body["stops_details"][0]["arrives_at"],
        json!("2030-05-01T10:30:00Z")
    );
    // The body is read as its type: a wrong one is a 400.
    for bad in [
        delay(json!("soon")),
        json!({}),
        json!({ "minutes": 5, "why": "x" }),
    ] {
        let (status, body) = c.send_as(STAFF, "POST", "/journeys/1/delay", bad).await;
        assert_eq!(status, 400, "{body}");
    }
    let (status, body) = c
        .send_as(STAFF, "POST", "/journeys/1/delay", delay(json!(0)))
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "minutes": ["A number of minutes from 1 to 1440."] })
        )
    );
    // What the action itself refuses.
    let (status, body) = c
        .send_as(STAFF, "POST", "/journeys/3/delay", delay(json!(5)))
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "detail": "The journey is arrived: it cannot be delayed." })
        )
    );
}

/// An action over the list's rows (`list_query`): `/stations/geojson`,
/// a GeoJSON layer of what the list shows, with its filters and ordering.
pub async fn a_list_action_maps_the_lists_rows(_db: &Db, c: &impl Client) {
    let (status, layer) = c.get("/stations/geojson?status=closed").await;
    assert_eq!(status, 200, "{layer}");
    assert_eq!(layer["type"], "FeatureCollection");
    let features = layer["features"].as_array().unwrap();
    let (_, list) = c.get("/stations?status=closed&fields=id").await;
    let ids = |items: &[Value]| -> Vec<Value> { items.iter().map(|i| i["id"].clone()).collect() };
    assert_eq!(
        ids(features),
        ids(list["results"].as_array().unwrap()),
        "the list's rows"
    );
    let first = &features[0];
    assert_eq!(first["type"], "Feature");
    assert_eq!(first["properties"]["status"], "closed");
    assert!(
        first["geometry"].is_null() || first["geometry"]["type"] == "Point",
        "{first}"
    );
    // Every row, in the list's order, without its page.
    let (_, all) = c.get("/stations/geojson?ordering=-name").await;
    let (_, list) = c
        .get("/stations?ordering=-name&fields=id&page_size=1000")
        .await;
    assert_eq!(
        ids(all["features"].as_array().unwrap()),
        ids(list["results"].as_array().unwrap())
    );
    // A filter that does not read: a 400, as on the list.
    let (status, body) = c.get("/stations/geojson?min_platforms=many").await;
    assert_eq!(status, 400, "{body}");
}

/// A list action and an object action of the same name: `/stations/count`
/// counts every station, `/stations/{id}/count` the station's city's.
pub async fn a_list_and_an_object_action_share_a_name(_db: &Db, c: &impl Client) {
    let (status, all) = c.get("/stations/count").await;
    assert_eq!(status, 200, "{all}");
    let (_, list) = c.get("/stations?fields=id,city&page_size=1000").await;
    let rows = list["results"].as_array().unwrap();
    assert_eq!(all, json!(rows.len()));
    let first = &rows[0];
    let (status, city) = c.get(&format!("/stations/{}/count", first["id"])).await;
    assert_eq!(status, 200, "{city}");
    let same = rows.iter().filter(|r| r["city"] == first["city"]).count();
    assert_eq!(city, json!(same));
    // An object that does not exist: the object action's 404.
    let (status, _) = c.get("/stations/999999/count").await;
    assert_eq!(status, 404);
}

/// A resource's action with a segment of the path, beside its objects'
/// `{id}`.
pub async fn a_resource_action_reads_a_segment(_db: &Db, c: &impl Client) {
    let (status, body) = c.get("/stations/by_code/REN?fields=id,name").await;
    // The fields asked for, and those always sent.
    assert_eq!(
        (status, body),
        (
            200,
            json!({ "id": 2, "code": "REN", "name": "Rennes", "status": "open" })
        )
    );
    let (status, _) = c.get("/stations/by_code/XXX").await;
    assert_eq!(status, 404);
    // The objects are where they were.
    let (status, body) = c.get("/stations/2?fields=id").await;
    assert_eq!((status, body["code"].clone()), (200, json!("REN")));
}
