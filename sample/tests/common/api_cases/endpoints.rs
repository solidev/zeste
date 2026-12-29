//! A view and an endpoint, `who am I`, nested routes.

use super::*;

/// A view (the dashboard: two methods on its own path, a segment) and an
/// endpoint (what the signalling system calls), beside the resources.
pub async fn a_view_and_an_endpoint(_db: &Db, c: &impl Client) {
    let (status, body) = c.get_as(ALICE, "/dashboard").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({ "planned": 2, "running": 0, "arrived": 1, "cancelled": 1, "booked": 4 })
    );
    // The rules: anonymous, a 401; the refresh is the staff's.
    let (status, _) = c.get("/dashboard").await;
    assert_eq!(status, 401);
    let (status, _) = c.post_as(ALICE, "/dashboard").await;
    assert_eq!(status, 403);
    let (status, body) = c.post_as(STAFF, "/dashboard").await;
    assert_eq!((status, body), (200, json!({ "arrived": 0 })));
    // A segment, typed: a station's key; what is not one names nothing.
    let (status, body) = c.get_as(ALICE, "/dashboard/stations/1").await;
    assert_eq!(
        (status, body),
        (200, json!({ "station": 1, "departures": 2, "arrivals": 1 }))
    );
    let (status, _) = c.get_as(ALICE, "/dashboard/stations/paris").await;
    assert_eq!(status, 404);

    // The endpoint.
    let departed = |journey: &str| json!({ "journey": journey });
    let (status, body) = c
        .send_as(STAFF, "POST", "/signals/departed", departed("J100"))
        .await;
    assert_eq!(
        (status, body),
        (200, json!({ "journey": 1, "status": "running" }))
    );
    let (status, body) = c
        .send_as(STAFF, "POST", "/signals/departed", departed("J100"))
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "journey": ["Only a planned journey leaves."] })
        )
    );
    let (status, _) = c
        .send_as(STAFF, "POST", "/signals/departed", departed("J999"))
        .await;
    assert_eq!(status, 404);
    let (status, _) = c
        .send_as(ALICE, "POST", "/signals/departed", departed("J200"))
        .await;
    assert_eq!(status, 403);
    let (status, body) = c.get_as(ALICE, "/dashboard").await;
    assert_eq!((status, &body["running"]), (200, &json!(1)));
}

/// zeste-auth's `/auth/me`: read and changed by the accounts' API, two
/// methods on one path of a plugin, signed in by the railway's own tokens
/// as well as by a JWT.
pub async fn who_am_i(_db: &Db, c: &impl Client) {
    let (status, me) = c.get("/auth/me").await;
    assert_eq!(status, 401, "{me}");
    let (status, me) = c.get_as("alice-token", "/auth/me").await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["username"], "alice");
    let (status, me) = c
        .send_as(
            "alice-token",
            "PATCH",
            "/auth/me",
            json!({ "home_station": 1, "email": "alice@elsewhere.example" }),
        )
        .await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["home_station"], 1);
    // The sample verifies a new address: it waits for its confirmation.
    assert_eq!(me["email"], "alice@railway.example");
}

/// Nested routes: a station's notes, the stations of a region and the
/// notes under them (two levels, each parent checked), a note's replies
/// (a prefixed UUID in the path), a train's wagons (under it only), a
/// journey's reservations.
pub async fn nested_routes(_db: &Db, c: &impl Client) {
    // A note at Brest (3), one at Quimper (4), by the notes' own route.
    let note = |station: i64, text: &str| {
        let body = json!({ "text": text, "station": station });
        async move {
            let (status, note) = c.request("POST", "/notes", None, Some(body)).await;
            assert_eq!(status, 201, "{note}");
            note["id"].as_str().unwrap_or_default().to_owned()
        }
    };
    let (brest, quimper) = (note(3, "Windy").await, note(4, "Shut").await);
    // A station's notes; another station's note is not found under it.
    let (status, page) = c.get("/stations/3/notes").await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(page["results"][0]["id"], json!(brest), "{page}");
    assert_eq!(page["results"].as_array().map(Vec::len), Some(1));
    assert_eq!(c.get(&format!("/stations/3/notes/{quimper}")).await.0, 404);
    // Created under a station: the URL's, whatever the body says.
    let (status, created) = c
        .request(
            "POST",
            "/stations/4/notes",
            None,
            Some(json!({ "text": "Open again", "station": 1 })),
        )
        .await;
    assert_eq!((status, &created["station"]), (201, &json!(4)), "{created}");
    // The stations of a region, and the notes of one of them: the station
    // checked inside its region.
    assert_eq!(ids(c, "/regions/3/stations").await, [3, 4]);
    let (status, page) = c.get("/regions/3/stations/4/notes").await;
    assert_eq!(status, 200);
    assert_eq!(page["results"].as_array().map(Vec::len), Some(2));
    assert_eq!(c.get("/regions/2/stations/4/notes").await.0, 404);
    assert_eq!(c.get("/regions/99/stations").await.0, 404);
    // A note's replies, its key a prefixed UUID in the path.
    let (status, reply) = c
        .request(
            "POST",
            &format!("/notes/{brest}/replies"),
            None,
            Some(json!({ "text": "Indeed" })),
        )
        .await;
    assert_eq!((status, &reply["note"]), (201, &json!(brest)), "{reply}");
    let (status, page) = c.get(&format!("/notes/{brest}/replies")).await;
    assert_eq!(status, 200);
    assert_eq!(page["results"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        c.get(&format!("/notes/{quimper}/replies")).await.1["results"],
        json!([])
    );
    assert_eq!(c.get("/notes/note_12/replies").await.0, 404);
    // A train's wagons: under it only, for whoever may see the train.
    assert_eq!(ids_as(c, ALICE, "/trains/1/wagons").await, [1, 2, 3]);
    assert_eq!(c.get_as(ALICE, "/wagons").await.0, 404);
    // Anonymous: the wagons' rules answer first, before the train is read.
    assert_eq!(c.get("/trains/1/wagons").await.0, 401);
    let (status, wagon) = c
        .send_as(
            STAFF,
            "POST",
            "/trains/3/wagons",
            json!({ "position": 2, "kind": "seats", "capacity": 40 }),
        )
        .await;
    assert_eq!((status, &wagon["train"]), (201, &json!(3)), "{wagon}");
    // A journey's reservations, by a cursor.
    assert_eq!(
        ids_as(c, ROOT, "/journeys/1/reservations").await,
        [5, 3, 2, 1]
    );
    assert_eq!(
        c.get_as(
            ROOT,
            "/journeys/2/reservations/00000000-0000-7000-8000-000000000201"
        )
        .await
        .0,
        404
    );
}
