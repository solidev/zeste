//! Writes: the stations', a deletion tried first, a many-to-many written as
//! a set.

use super::*;

pub async fn stations_write(_db: &Db, c: &impl Client) {
    let nantes = json!({ "code": "NTE", "name": "Nantes", "city": "Nantes", "region": 1 });
    // Reading is open; writing is for the staff.
    let (status, _) = c
        .request("POST", "/stations", None, Some(nantes.clone()))
        .await;
    assert_eq!(status, 401);
    assert_eq!(
        c.send_as(CAROL, "POST", "/stations", nantes.clone())
            .await
            .0,
        403
    );
    assert_eq!(
        c.send_as(CAROL, "PATCH", "/stations/1", json!({})).await.0,
        403
    );

    // Created with the defaults of the fields that were not sent.
    let (status, body) = c.send_as(STAFF, "POST", "/stations", nantes).await;
    assert_eq!(status, 201, "{body}");
    // Its key, as the sequence gave it: read, not written down.
    let station = body["id"].as_i64().expect("an id");
    assert_eq!(
        body,
        json!({ "id": station, "code": "NTE", "name": "Nantes", "city": "Nantes", "status": "open",
                "platforms": 0, "services": [], "opened": null, "opens_at": null, "region": 1, "manager": null, "photo": null, "position": null,
                "facilities": { "bike_places": 0, "languages": [], "step_free": null } })
    );
    assert_eq!(
        c.get(&format!("/stations/{station}")).await.1["name"],
        json!("Nantes")
    );
    // A time of day, written without its seconds, read with them.
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            &format!("/stations/{station}"),
            json!({ "opens_at": "06:45" }),
        )
        .await;
    assert_eq!(
        (status, &body["opens_at"]),
        (200, &json!("06:45:00")),
        "{body}"
    );
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            &format!("/stations/{station}"),
            json!({ "opens_at": "25:00" }),
        )
        .await;
    assert_eq!(status, 400, "{body}");

    // A typed JSON field: read as its type, a mistake said at its key;
    // a field sent replaces the stored value.
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            &format!("/stations/{station}"),
            json!({ "facilities": { "bike_places": "many", "languages": ["fr", 3] } }),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body,
        json!({ "facilities": { "bike_places": ["A valid integer is required."] } })
    );
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            &format!("/stations/{station}"),
            json!({ "facilities": { "languages": ["fr", 3] } }),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body,
        json!({ "facilities": { "languages": { "1": ["Not a valid string."] } } })
    );
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            &format!("/stations/{station}"),
            json!({ "facilities": { "bike_places": 12 } }),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["facilities"],
        json!({ "bike_places": 12, "languages": [], "step_free": null })
    );

    // Every error of a body is reported, per field.
    let (status, body) = c.send_as(STAFF, "POST", "/stations", json!({})).await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({
            "code": ["This field is required."],
            "name": ["This field is required."],
            "city": ["This field is required."],
            "region": ["This field is required."],
        })
    );
    let bad = json!({
        "code": "far-too-long", "name": "  ", "city": "x", "status": "burning",
        "platforms": 99, "services": "wifi", "opened": "yesterday", "region": 404,
        "manager": 404,
    });
    let (status, body) = c.send_as(STAFF, "POST", "/stations", bad).await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({
            "code": ["Ensure this field has no more than 8 characters.", "Use upper case."],
            "name": ["This field may not be blank."],
            "status": ["\"burning\" is not a valid choice."],
            "platforms": ["Ensure this value is less than or equal to 50."],
            "services": ["Invalid value."],
            "opened": ["Expected a date as YYYY-MM-DD."],
            "region": ["Invalid pk \"404\" - object does not exist."],
            "manager": ["Invalid pk \"404\" - object does not exist."],
        })
    );
    // JSON values are read strictly: a number is not a text that looks
    // like one.
    let (status, body) = c
        .send_as(STAFF, "PATCH", "/stations/1", json!({ "platforms": "12" }))
        .await;
    assert_eq!(
        (status, body),
        (400, json!({ "platforms": ["Invalid value."] }))
    );
    // A code is not used twice: told on its field, before the database
    // has to refuse.
    let (status, body) = c
        .send_as(
            STAFF,
            "POST",
            "/stations",
            json!({ "code": " NTE ", "name": "Other", "city": "x", "region": 1 }),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "code": ["An object with this value already exists."] })
        )
    );
    // Its own code is not someone else's.
    let same = json!({ "code": "NTE", "name": "Nantes" });
    assert_eq!(
        c.send_as(STAFF, "PATCH", &format!("/stations/{station}"), same)
            .await
            .0,
        200
    );
    // Nothing was created by the refused requests.
    assert_eq!(c.get("/stations").await.1["nav"]["count"], json!(7));

    // PATCH changes what is sent and nothing else.
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            "/stations/3?fields=platforms,services",
            json!({ "platforms": 7, "services": ["wifi", "bikes"] }),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    // The answer follows the request's field selection.
    assert_eq!(
        body,
        json!({ "id": 3, "code": "BRE", "name": "Brest", "status": "open", "platforms": 7,
                "services": ["wifi", "bikes"] })
    );
    // A nullable field is emptied with null; text is kept without the
    // spaces around it.
    let (_, body) = c
        .send_as(
            STAFF,
            "PATCH",
            "/stations/2",
            json!({ "manager": null, "name": "  Rennes  " }),
        )
        .await;
    assert_eq!(
        (&body["manager"], &body["name"]),
        (&json!(null), &json!("Rennes"))
    );
    // PUT wants every required field; the others keep their value.
    let (status, body) = c
        .send_as(STAFF, "PUT", "/stations/3", json!({ "name": "Brest" }))
        .await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({
            "code": ["This field is required."],
            "city": ["This field is required."],
            "region": ["This field is required."],
        })
    );
    assert_eq!(
        c.send_as(STAFF, "PATCH", "/stations/99", json!({})).await.0,
        404
    );

    // The same for a train's number.
    let (status, body) = c
        .send_as(
            STAFF,
            "POST",
            "/trains",
            json!({ "number": "TGV8601", "name": "Twin", "kind": "passenger", "depot": 1 }),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "number": ["An object with this value already exists."] })
        )
    );
}

pub async fn a_deletion_is_tried_first(_db: &Db, c: &impl Client) {
    // Deleting is only tried: the answer tells what would go with the
    // station, and nothing is deleted. Quimper has nothing.
    assert_eq!(c.request("DELETE", "/stations/4", None, None).await.0, 401);
    assert_eq!(
        c.request("DELETE", "/stations/4", Some(CAROL), None)
            .await
            .0,
        403
    );
    let (status, tried) = c.request("DELETE", "/stations/4", Some(STAFF), None).await;
    assert_eq!(status, 200, "{tried}");
    assert_eq!(
        tried,
        json!({ "count": 1, "details": [["network_station", 1]] })
    );
    assert_eq!(c.get("/stations/4").await.0, 200);
    // `confirm` is typed (`StationDelete`): a value it does not know is a
    // 400 naming it, before anything is tried.
    let (status, refused) = c
        .request("DELETE", "/stations/4?confirm=sure", Some(STAFF), None)
        .await;
    assert_eq!(status, 400, "{refused}");
    assert!(refused.to_string().contains("confirm"), "{refused}");
    assert_eq!(c.get("/stations/4").await.0, 200);
    // With `confirm=yes` it is done, and answered the same.
    let (status, done) = c
        .request("DELETE", "/stations/4?confirm=yes", Some(STAFF), None)
        .await;
    assert_eq!((status, &done), (200, &tried));
    assert_eq!(c.get("/stations/4").await.0, 404);

    // A station trains are kept at, or journeys leave from, is protected by
    // the models (`on_delete = restrict`): refused, not half done, with a
    // 409 that names the key.
    let (status, body) = c
        .request("DELETE", "/stations/1?confirm=yes", Some(STAFF), None)
        .await;
    assert_eq!(status, 409, "{body}");
    let by = body["referenced_by"].as_str().unwrap_or_default();
    assert!(
        [
            "fleet_train.depot_id",
            "timetable_journey.origin_id",
            "timetable_journey.destination_id",
            "timetable_stop.station_id"
        ]
        .contains(&by),
        "{body}"
    );
    assert_eq!(c.get("/stations/1").await.0, 200);

    // The same refusal from the database itself, for a resource that
    // deletes with one `DELETE` (a train journeys point to, with
    // `restrict`): a 409 too, that names the table, not a 400.
    let (status, body) = c.request("DELETE", "/trains/1", Some(STAFF), None).await;
    assert_eq!(status, 409, "{body}");
    let by = body["referenced_by"].as_str().unwrap_or_default();
    assert!(
        ["timetable_journey", "booking_reservation"].contains(&by),
        "{body}"
    );
    assert_eq!(
        c.request("GET", "/trains/1", Some(STAFF), None).await.0,
        200
    );

    // A journey goes with what the models say depends on it, in another
    // domain too: its stops, and its reservations.
    let (status, body) = c.request("DELETE", "/journeys/1", Some(STAFF), None).await;
    assert_eq!(status, 204, "{body}");
    assert_eq!(c.get("/journeys/1").await.0, 404);
    assert_eq!(ids_as(c, STAFF, "/reservations").await, vec![4]);
}

/// A many-to-many field of an input (`#[input(m2m = LINE_IMAGES)]`): the
/// ids sent become the set, each must exist, a write without it leaves
/// it.
pub async fn a_many_to_many_is_written_as_a_set(db: &Db, c: &impl Client) {
    let rows: Vec<(i64,)> = db
        .query_sql(
            "INSERT INTO network_image (file) VALUES ('a.png'), ('b.png'), ('c.png') RETURNING id",
            &[],
        )
        .await
        .unwrap();
    let [a, b, cc] = [rows[0].0, rows[1].0, rows[2].0];
    let (status, created) = c
        .request(
            "POST",
            "/lines",
            Some(STAFF),
            Some(json!({ "code": "L9", "name": "Ligne 9", "images": [a] })),
        )
        .await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["images"], json!([a]), "set on a creation");
    let line = format!("/lines/{}", created["id"]);
    let line = line.as_str();
    let images = |body: &Value| body["images"].clone();
    let patch = |images: Value| async move {
        c.request(
            "PATCH",
            line,
            Some(STAFF),
            Some(json!({ "images": images })),
        )
        .await
    };
    let (status, body) = patch(json!([b, a, a])).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(images(&body), json!([a, b]), "a set: once each");
    let (status, body) = patch(json!([b, cc])).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(images(&body), json!([b, cc]), "replaced");
    // A write without it leaves it.
    let (status, body) = c
        .request(
            "PATCH",
            line,
            Some(STAFF),
            Some(json!({ "name": "Ligne 1" })),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(images(&body), json!([b, cc]));
    // An id that is not an image's: a 400 on the field, nothing written.
    let (status, body) = patch(json!([a, 999_999])).await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body["images"][0]
            .as_str()
            .unwrap_or_default()
            .contains("999999"),
        "{body}"
    );
    let (_, body) = c.get(&format!("{line}?fields=images")).await;
    assert_eq!(images(&body), json!([b, cc]));
    // Emptied.
    let (status, body) = patch(json!([])).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(images(&body), json!([]));
    // Not required: a creation without it has none.
    let (status, created) = c
        .request(
            "POST",
            "/lines",
            Some(STAFF),
            Some(json!({ "code": "L10", "name": "Ligne 10" })),
        )
        .await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["images"], json!([]));
}
