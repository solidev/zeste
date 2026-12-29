//! The railway's paginations: the reservations by a cursor, the trains by
//! limit and offset, the stations by pages. The book's "Pagination" quotes
//! them.

use sample::api::booking::reservations::ReservationResource;
use sample::api::fleet::trains::TrainResource;
use serde_json::{Value, json};
use zeste::testing::Test;

fn codes(page: &Value) -> Vec<&str> {
    page["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["code"].as_str().unwrap())
        .collect()
}

// ANCHOR: cursor
/// The reservations, two by two, by a cursor: the newest first, then back.
#[zeste::test(seed = "../seed.sql")]
async fn the_reservations_by_a_cursor(t: Test) {
    let staff = t.client().token("staff-token");
    let first = staff.get("/reservations?page_size=2").await.json();
    assert_eq!(
        first["parameters"],
        json!({ "cursor": "cursor", "pagesize": "page_size" })
    );
    assert_eq!(codes(&first), ["R0005", "R0004"]);
    assert_eq!(first["nav"]["prev"], Value::Null);
    // The next page: the cursor sent back as it was given.
    let next = first["nav"]["next"].as_str().unwrap();
    let second = staff
        .get(&format!("/reservations?page_size=2&cursor={next}"))
        .await
        .json();
    assert_eq!(codes(&second), ["R0003", "R0002"]);
    // And the one before it: the first again.
    let prev = second["nav"]["prev"].as_str().unwrap();
    let back = staff
        .get(&format!("/reservations?page_size=2&cursor={prev}"))
        .await
        .json();
    assert_eq!(codes(&back), ["R0005", "R0004"]);

    // A cursor holds its ordering: another one with it is a 400.
    let refused = staff
        .get(&format!("/reservations?ordering=code&cursor={next}"))
        .await;
    assert_eq!(refused.status(), 400);
}
// ANCHOR_END: cursor

// ANCHOR: client
/// The test client follows `next` and `prev`, in the list's mode.
#[zeste::test(seed = "../seed.sql")]
async fn the_client_follows_the_pages(t: Test) {
    let staff = t.client().token("staff-token");
    let mut page = staff
        .list::<ReservationResource>()
        .param("page_size", 2)
        .await;
    let mut seen = Vec::new();
    loop {
        seen.extend(page.results.iter().map(|r| r.code.clone().unwrap()));
        match page.next() {
            Some(next) => page = next.await,
            None => break,
        }
    }
    assert_eq!(seen, ["R0005", "R0004", "R0003", "R0002", "R0001"]);

    let trains = staff.list::<TrainResource>().param("limit", 2).await;
    assert_eq!(trains.nav()["next"], 2);
    let rest = trains.next().unwrap().await;
    assert_eq!((rest.len(), &rest.nav()["next"]), (1, &Value::Null));
}
// ANCHOR_END: client

// ANCHOR: offset
/// The trains by limit and offset.
#[zeste::test(seed = "../seed.sql")]
async fn the_trains_by_limit_and_offset(t: Test) {
    let staff = t.client().token("staff-token");
    let page = staff.get("/trains?limit=2&offset=1").await.json();
    assert_eq!(
        page["parameters"],
        json!({ "limit": "limit", "offset": "offset" })
    );
    assert_eq!(
        page["nav"],
        json!({ "limit": 2, "offset": 1, "next": null, "prev": 0, "count": 3 })
    );
    let refused = staff.get("/trains?offset=last").await;
    assert_eq!(refused.status(), 400);
    assert_eq!(
        refused.json()["detail"],
        "`offset` is how many rows to skip, from 0: `last` is not."
    );
}
// ANCHOR_END: offset
