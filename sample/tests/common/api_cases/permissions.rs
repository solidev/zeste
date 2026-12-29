//! Who may do what: the rules, the modes (which rows, which fields).

use super::*;

pub async fn rules_say_who_may_do_what(_db: &Db, c: &impl Client) {
    let unauthorized =
        json!({ "detail": "Authentication credentials were not provided or are invalid." });
    // The timetable and the stations are open; the trains and the
    // reservations need a user.
    assert_eq!(c.get("/stations").await.0, 200);
    assert_eq!(c.get("/journeys/1/rooms").await.0, 200);
    for uri in [
        "/trains",
        "/trains/1",
        "/reservations",
        "/reservations/00000000-0000-7000-8000-000000000201",
    ] {
        let (status, body) = c.get(uri).await;
        assert_eq!((status, &body), (401, &unauthorized), "{uri}");
    }
    // A token nobody has is refused, even where anonymous access is allowed.
    let (status, body) = c.get_as("no-such-token", "/stations").await;
    assert_eq!((status, &body), (401, &unauthorized));

    // Signed in is enough to read the trains, not to write them.
    assert_eq!(c.get_as(CAROL, "/trains").await.0, 200);
    let train = json!({ "number": "X1", "name": "Extra", "kind": "freight", "depot": 1 });
    assert_eq!(
        c.send_as(CAROL, "POST", "/trains", train.clone()).await.0,
        403
    );
    assert_eq!(c.send_as(STAFF, "POST", "/trains", train).await.0, 201);
    // An action has its rule too: only the staff delays a journey.
    let delay = json!({ "minutes": 10 });
    let (status, _) = c
        .request("POST", "/journeys/1/delay", None, Some(delay.clone()))
        .await;
    assert_eq!(status, 401);
    assert_eq!(
        c.send_as(ALICE, "POST", "/journeys/1/delay", delay).await.0,
        403
    );
    // No rule lets anyone but a superuser change a reservation.
    assert_eq!(
        c.send_as(
            STAFF,
            "PATCH",
            "/reservations/00000000-0000-7000-8000-000000000201",
            json!({})
        )
        .await
        .0,
        403
    );
    assert_eq!(
        c.send_as(
            ALICE,
            "PATCH",
            "/reservations/00000000-0000-7000-8000-000000000201",
            json!({})
        )
        .await
        .0,
        403
    );
}

pub async fn the_mode_says_which_rows_and_which_fields(_db: &Db, c: &impl Client) {
    // The staff: every reservation. Default ordering: newest first.
    assert_eq!(ids_as(c, STAFF, "/reservations").await, vec![5, 4, 3, 2, 1]);
    assert_eq!(ids_as(c, ROOT, "/reservations").await, vec![5, 4, 3, 2, 1]);
    // The others: those they made, but not those cancelled (Bob's 3)…
    assert_eq!(ids_as(c, ALICE, "/reservations").await, vec![2, 1]);
    assert_eq!(ids_as(c, BOB, "/reservations").await, vec![5, 4]);
    // The status is an enum of choices: its filter takes one of them, and
    // refuses another value, where a text matched nothing and said so to
    // no one.
    let booked = ids_as(c, STAFF, "/reservations?status=booked").await;
    let cancelled = ids_as(c, STAFF, "/reservations?status=cancelled").await;
    assert_eq!(booked.len() + cancelled.len(), 5);
    assert!(!booked.is_empty());
    let (status, body) = c.get_as(STAFF, "/reservations?status=bookd").await;
    assert_eq!(status, 400, "{body}");
    assert!(body["status"][0].is_string(), "{body}");
    // … which a retrieve shows: the mode's query knows the action
    // (`action_is!`).
    let (status, body) = c
        .get_as(BOB, "/reservations/00000000-0000-7000-8000-000000000203")
        .await;
    assert_eq!((status, &body["status"]), (200, &json!("cancelled")));
    // Signed in without any: an empty list, not an error.
    assert_eq!(ids_as(c, CAROL, "/reservations").await, Vec::<i64>::new());

    // Filters, search and ordering apply inside the mode's rows.
    assert_eq!(
        ids_as(c, BOB, "/reservations?status=booked").await,
        vec![5, 4]
    );
    assert_eq!(
        ids_as(c, BOB, "/reservations?status=cancelled").await,
        Vec::<i64>::new()
    );
    assert_eq!(ids_as(c, BOB, "/reservations?kind=goods").await, vec![4]);
    // A filter that reads who asks: the staff made none of them.
    assert_eq!(
        ids_as(c, STAFF, "/reservations?mine=1").await,
        Vec::<i64>::new()
    );
    assert_eq!(
        ids_as(c, STAFF, "/reservations?mine=false").await,
        vec![5, 4, 3, 2, 1]
    );
    assert_eq!(
        ids_as(c, ALICE, "/reservations?mine=true").await,
        vec![2, 1]
    );
    assert_eq!(
        ids_as(c, STAFF, "/reservations?journey=1&ordering=id").await,
        vec![1, 2, 3, 5]
    );
    assert_eq!(
        ids_as(c, ALICE, "/reservations?journey=2").await,
        Vec::<i64>::new()
    );
    // Outside the mode's rows an object does not exist.
    assert_eq!(
        c.get_as(ALICE, "/reservations/00000000-0000-7000-8000-000000000204")
            .await
            .0,
        404
    );
    assert_eq!(
        c.get_as(BOB, "/reservations/00000000-0000-7000-8000-000000000204")
            .await
            .0,
        200
    );

    // The mode hides a field: it is not sent, and cannot be asked for.
    let (_, body) = c
        .get_as(STAFF, "/reservations/00000000-0000-7000-8000-000000000201")
        .await;
    assert_eq!(
        body,
        json!({ "id": "00000000-0000-7000-8000-000000000201", "code": "R0001", "status": "booked", "journey": 1, "wagon": 1,
                "passenger": "00000000-0000-7000-8000-000000000101", "goods": null, "seat": 1, "booked_by": 3,
                "created": "2030-01-01T10:00:00Z", "signature": null })
    );
    // A binary column, in base64 as DRF sends it.
    let (_, body) = c
        .get_as(STAFF, "/reservations/00000000-0000-7000-8000-000000000202")
        .await;
    assert_eq!(body["signature"], json!("AP8Q"));
    let (_, body) = c
        .get_as(ALICE, "/reservations/00000000-0000-7000-8000-000000000201")
        .await;
    assert_eq!(body.get("booked_by"), None, "{body}");
    assert_eq!(
        body["passenger"],
        json!("00000000-0000-7000-8000-000000000101")
    );
    let (status, body) = c
        .get_as(
            ALICE,
            "/reservations/00000000-0000-7000-8000-000000000201?fields=booked_by",
        )
        .await;
    assert_eq!((status, body.get("booked_by")), (200, None), "{body}");

    // Nested objects, one of them behind a key that can be null.
    let (_, body) = c
        .get_as(
            BOB,
            "/reservations?fields=journey_details,passenger_details&omit=code,status",
        )
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": "00000000-0000-7000-8000-000000000205",
              "journey_details": { "id": 1, "code": "J100", "departs_at": "2030-05-01T08:00:00Z" },
              "passenger_details": { "id": "00000000-0000-7000-8000-000000000102", "name": "Bob Buffer", "email": "bob@example.org" } },
            { "id": "00000000-0000-7000-8000-000000000204",
              "journey_details": { "id": 2, "code": "J200", "departs_at": "2030-05-01T22:00:00Z" },
              "passenger_details": null },
        ])
    );
}

/// Grants on the lines: Alice may edit line 901 by herself; her group
/// `shippers` (Bob's too) reads line 902. The lines she may edit, and
/// each line's levels, as each of them asks.
pub async fn grants_of_lines(db: &Db, c: &impl Client) {
    db.batch_execute(
        "INSERT INTO network_line (id, code, name, created, updated)
           VALUES (901, 'G1', 'Granted', now(), now()), (902, 'G2', 'Shared', now(), now());
         INSERT INTO network_line_grant (target_id, user_id, group_id, permission)
           VALUES (901, 3, NULL, 'EDIT'), (902, NULL, 2, 'READ');",
    )
    .await
    .unwrap();
    let (status, body) = c.get_as(ALICE, "/lines/editable").await;
    assert_eq!((status, body), (200, json!([901])));
    let (_, body) = c.get_as(BOB, "/lines/editable").await;
    assert_eq!(body, json!([]));
    assert_eq!(c.get("/lines/editable").await.0, 401);
    let levels = |body: Value| -> Vec<Value> {
        let rows = body.get("results").cloned().unwrap_or(body);
        rows.as_array()
            .unwrap()
            .iter()
            .map(|l| l["user_level"].clone())
            .collect()
    };
    let (_, body) = c
        .get_as(ALICE, "/lines?fields=id,user_level&ordering=id")
        .await;
    assert_eq!(levels(body), [json!(["edit", "read"]), json!(["read"])]);
    let (_, body) = c
        .get_as(BOB, "/lines?fields=id,user_level&ordering=id")
        .await;
    assert_eq!(levels(body), [json!([]), json!(["read"])]);

    // A resource whose mode is `Line::granted`: each user's lines only, a
    // line outside them a 404; the staff's mode sees every line.
    let ids = |body: Value| -> Vec<Value> {
        let rows = body.get("results").cloned().unwrap_or(body);
        rows.as_array()
            .unwrap()
            .iter()
            .map(|l| l["id"].clone())
            .collect()
    };
    let (_, body) = c.get_as(ALICE, "/granted_lines?fields=id,user_level").await;
    assert_eq!(ids(body.clone()), [json!(901), json!(902)]);
    assert_eq!(levels(body), [json!(["edit", "read"]), json!(["read"])]);
    let (_, body) = c.get_as(BOB, "/granted_lines").await;
    assert_eq!(ids(body), [json!(902)]);
    assert_eq!(c.get_as(BOB, "/granted_lines/901").await.0, 404);
    assert_eq!(c.get_as(BOB, "/granted_lines/902").await.0, 200);
    let (_, body) = c.get_as(CAROL, "/granted_lines").await;
    assert!(ids(body).is_empty());
    let (_, body) = c.get_as(STAFF, "/granted_lines").await;
    assert_eq!(ids(body), [json!(901), json!(902)]);
    assert_eq!(c.get("/granted_lines").await.0, 401);
}
