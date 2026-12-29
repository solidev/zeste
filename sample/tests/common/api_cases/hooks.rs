//! Hooks: fields that must come together, a model's hook on a patch, the
//! bookings' checks.

use super::*;

pub async fn hooks_check_what_fields_must_be_together(_db: &Db, c: &impl Client) {
    let journey = |extra: Value| {
        let mut body = json!({
            "code": "J900", "train": 1, "origin": 1, "destination": 5,
            "departs_at": "2030-06-01T08:00:00Z", "arrives_at": "2030-06-01T13:00:00Z",
        });
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        body
    };
    let (status, body) = c
        .send_as(
            STAFF,
            "POST",
            "/journeys",
            journey(json!({ "destination": 1 })),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "destination": ["A journey goes somewhere else."] })
        )
    );
    let (status, body) = c
        .send_as(
            STAFF,
            "POST",
            "/journeys",
            journey(json!({ "arrives_at": "2030-06-01T07:00:00Z" })),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "arrives_at": ["A journey arrives after it leaves."] })
        )
    );
    let (status, body) = c
        .send_as(STAFF, "POST", "/journeys", journey(json!({})))
        .await;
    assert_eq!(status, 201, "{body}");
    let journey_id = body["id"].as_i64().expect("an id");
    assert_eq!(
        body,
        json!({ "id": journey_id, "code": "J900", "status": "planned", "train": 1, "driver": null,
                "origin": 1, "destination": 5, "departs_at": "2030-06-01T08:00:00Z",
                "arrives_at": "2030-06-01T13:00:00Z" })
    );
    // On a change the check sees what is sent and what is already there.
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            &format!("/journeys/{journey_id}"),
            json!({ "origin": 5 }),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "destination": ["A journey goes somewhere else."] })
        )
    );
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            &format!("/journeys/{journey_id}"),
            json!({ "arrives_at": "2030-06-01T14:00:00Z", "driver": 2 }),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        (&body["arrives_at"], &body["driver"]),
        (&json!("2030-06-01T14:00:00Z"), &json!(2))
    );
}

/// A model's hook runs on a resource's write too: `PATCH /journeys/2`
/// moving the departure moves the stops (`MoveStops`); moving the arrival
/// alone does not.
pub async fn a_models_hook_runs_on_a_patch(db: &Db, c: &impl Client) {
    use timetable_models::Stop;
    use zeste::prelude::*;
    let times = || async {
        db.all(
            &Query::<Stop>::new()
                .filter(Stop::journey_id().eq(zeste::db::Id::new(2)))
                .order_by([Stop::rank().asc()]),
        )
        .await
        .unwrap()
        .into_iter()
        .map(|stop| stop.arrives_at)
        .collect::<Vec<_>>()
    };
    let before = times().await;
    assert!(
        before.iter().any(Option::is_some),
        "journey 2 has stop times"
    );
    let journey = c.get("/journeys/2?fields=departs_at,arrives_at").await.1;
    let at = |field: &str| {
        journey[field]
            .as_str()
            .unwrap()
            .parse::<jiff::Timestamp>()
            .unwrap()
    };
    let (departs, arrives) = (at("departs_at"), at("arrives_at"));

    let later =
        |t: jiff::Timestamp, minutes| (t + jiff::SignedDuration::from_mins(minutes)).to_string();
    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            "/journeys/2",
            json!({ "departs_at": later(departs, 15), "arrives_at": later(arrives, 15) }),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    let moved: Vec<_> = before
        .iter()
        .map(|t| t.map(|t| t + jiff::SignedDuration::from_mins(15)))
        .collect();
    assert_eq!(times().await, moved);

    let (status, body) = c
        .send_as(
            STAFF,
            "PATCH",
            "/journeys/2",
            json!({ "arrives_at": later(arrives, 45) }),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(times().await, moved, "the departure did not move");
}

pub async fn booking(_db: &Db, c: &impl Client) {
    let seat = |wagon: i64, seat: Value| json!({ "journey": 1, "wagon": wagon, "passenger": "00000000-0000-7000-8000-000000000103", "seat": seat });
    let refused = |field: &str, message: &str| (400, json!({ field: [message] }));
    // A reservation needs a user.
    let (status, _) = c
        .request("POST", "/reservations", None, Some(seat(2, json!(1))))
        .await;
    assert_eq!(status, 401);

    // What booking refuses, said on the field it is about.
    let cases = [
        (seat(1, json!(1)), refused("seat", "This seat is taken.")),
        (
            seat(1, json!(9)),
            refused("seat", "Choose a seat the wagon has."),
        ),
        (
            seat(1, json!(null)),
            refused("seat", "Choose a seat the wagon has."),
        ),
        (
            seat(6, json!(1)),
            refused("wagon", "This wagon is not part of the journey's train."),
        ),
        (
            json!({ "journey": 2, "wagon": 4, "passenger": "00000000-0000-7000-8000-000000000103", "seat": 1 }),
            refused("wagon", "This wagon does not take that."),
        ),
        (
            json!({ "journey": 2, "wagon": 4, "goods": 3 }),
            refused("wagon", "Not enough room: 600 kg left."),
        ),
        (
            json!({ "journey": 3, "wagon": 1, "passenger": "00000000-0000-7000-8000-000000000103", "seat": 4 }),
            refused("journey", "The journey is arrived: it cannot be booked."),
        ),
    ];
    for (body, expected) in cases {
        let answer = c
            .send_as(CAROL, "POST", "/reservations", body.clone())
            .await;
        assert_eq!(answer, expected, "{body}");
    }
    let (status, body) = c
        .send_as(
            CAROL,
            "POST",
            "/reservations",
            json!({ "journey": 1, "wagon": 1 }),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            400,
            json!({ "detail": "A reservation is for a passenger or for goods." })
        )
    );
    assert_eq!(ids_as(c, CAROL, "/reservations").await, Vec::<i64>::new());

    // Granted: the creation sets the code and who made it, which the
    // user's own mode does not show.
    let (status, body) = c
        .send_as(CAROL, "POST", "/reservations", seat(1, json!(3)))
        .await;
    assert_eq!(status, 201, "{body}");
    let code = body["code"].as_str().unwrap().to_owned();
    let reservation = body["id"].as_str().expect("an id").to_owned();
    assert!(code.starts_with('R') && code.len() > 6, "{code}");
    assert_eq!(
        (&body["id"], &body["status"], &body["seat"]),
        (&json!(reservation), &json!("booked"), &json!(3))
    );
    assert_eq!(body.get("booked_by"), None);
    let (_, body) = c
        .get_as(STAFF, &format!("/reservations/{reservation}"))
        .await;
    assert_eq!(body["booked_by"], json!(5));
    // The room follows.
    let (_, body) = c.get("/journeys/1/rooms?kind=seats").await;
    assert_eq!(body[0]["free"], json!(1));
    let (status, body) = c
        .send_as(BOB, "POST", "/reservations", seat(1, json!(3)))
        .await;
    assert_eq!((status, body), refused("seat", "This seat is taken."));

    // Goods, by weight.
    let goods = json!({ "journey": 2, "wagon": 4, "goods": 2 });
    assert_eq!(
        c.send_as(CAROL, "POST", "/reservations", goods).await.0,
        201
    );
    let (_, body) = c.get("/journeys/2/rooms").await;
    assert_eq!(body[0]["free"], json!(300));

    // Cancelling gives the place back; only for one's own reservations.
    assert_eq!(
        c.post_as(BOB, &format!("/reservations/{reservation}/cancel"))
            .await
            .0,
        404
    );
    let (status, body) = c
        .post_as(CAROL, &format!("/reservations/{reservation}/cancel"))
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], json!("cancelled"));
    // Out of the list now, still there for the action: it says why.
    let (_, listed) = c.get_as(CAROL, "/reservations").await;
    assert!(
        !listed["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == json!(reservation))
    );
    let (status, body) = c
        .post_as(CAROL, &format!("/reservations/{reservation}/cancel"))
        .await;
    assert_eq!(
        (status, body),
        (
            409,
            json!({ "detail": "The reservation is already cancelled." })
        )
    );
    assert_eq!(
        c.send_as(BOB, "POST", "/reservations", seat(1, json!(3)))
            .await
            .0,
        201
    );
    // Deleting a reservation is the staff's.
    assert_eq!(
        c.request(
            "DELETE",
            &format!("/reservations/{reservation}"),
            Some(CAROL),
            None
        )
        .await
        .0,
        403
    );
    assert_eq!(
        c.request(
            "DELETE",
            &format!("/reservations/{reservation}"),
            Some(STAFF),
            None
        )
        .await
        .0,
        204
    );
}
