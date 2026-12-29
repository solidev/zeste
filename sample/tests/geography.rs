//! PostGIS in the railway: stations' positions, regions' outlines, the
//! distance between a journey's two stations.
#![cfg(feature = "axum")]

mod common;

use zeste::testing::Test;

use serde_json::{Value, json};

const STAFF: &str = "Bearer staff-token";

async fn send(
    app: &zeste::Application,
    state: &zeste::api::AppState,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (u16, Value) {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("Authorization", STAFF)
        .body(match body {
            Some(body) => Body::from(body.to_string()),
            None => Body::empty(),
        })
        .unwrap();
    let res = app.router(state.clone()).oneshot(request).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// The `key` of each row of a page, or of a list without pagination (an
/// array: the regions).
fn ids(page: &Value, key: &str) -> Vec<Value> {
    page.get("results")
        .unwrap_or(page)
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[key].clone())
        .collect()
}

#[cfg(feature = "axum")]
#[zeste::test(seed = "../seed.sql")]
async fn positions_outlines_and_distances(t: Test) {
    let db = t.db.clone();
    let app = sample::bare_app();
    let state = app.state(db);

    // Positions, written and read as {lng, lat}.
    for (id, lng, lat) in [
        (1, 2.3212, 48.8412),  // Paris Montparnasse
        (2, -1.6725, 48.1035), // Rennes
        (3, -4.4794, 48.3880), // Brest
        (5, 1.4537, 43.6111),  // Toulouse
        (6, 9.2042, 45.4862),  // Milano
    ] {
        let (status, station) = send(
            &app,
            &state,
            "PATCH",
            &format!("/stations/{id}"),
            Some(json!({ "position": { "lng": lng, "lat": lat } })),
        )
        .await;
        assert_eq!(status, 200, "{station}");
        assert_eq!(station["position"], json!({ "lng": lng, "lat": lat }));
    }
    let (status, body) = send(
        &app,
        &state,
        "PATCH",
        "/stations/4",
        Some(json!({ "position": "here" })),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert!(body.get("position").is_some(), "{body}");

    // Near a point: Paris and Rennes within 320 km of Paris, not Brest.
    let (_, page) = send(
        &app,
        &state,
        "GET",
        "/stations?near=2.3212,48.8412,320&ordering=id",
        None,
    )
    .await;
    assert_eq!(ids(&page, "id"), [json!(1), json!(2)]);

    // A journey's distance: between two columns, through two relations.
    let (_, page) = send(
        &app,
        &state,
        "GET",
        "/journeys?include=distance&ordering=id",
        None,
    )
    .await;
    let km: Vec<i64> = page["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| (j["distance"].as_f64().unwrap() / 1000.0).round() as i64)
        .collect();
    // Paris–Brest, Rennes–Toulouse, Brest–Paris, Paris–Milano (great circles: 502, 555, 502, 640).
    for (got, sphere) in km.iter().zip([502, 555, 502, 640]) {
        assert!((got - sphere).abs() <= 3, "{km:?}");
    }
    let (_, page) = send(
        &app,
        &state,
        "GET",
        "/journeys?min_km=520&ordering=id",
        None,
    )
    .await;
    assert_eq!(ids(&page, "code"), [json!("J200"), json!("J400")]);

    // An outline: a multipolygon in GeoJSON, around Paris.
    let paris = json!({ "type": "MultiPolygon", "coordinates": [[[[2.2, 48.8], [2.5, 48.8], [2.5, 48.9], [2.2, 48.9], [2.2, 48.8]]]] });
    let (status, region) = send(
        &app,
        &state,
        "PATCH",
        "/regions/1?include=shape,area",
        Some(json!({ "shape": paris })),
    )
    .await;
    assert_eq!(status, 200, "{region}");
    assert_eq!(region["shape"], paris);
    let area = region["area"].as_f64().unwrap();
    // 0.3° by 0.1° at 48.85° N: about 22 km by 11 km.
    assert!((240e6..250e6).contains(&area), "{area}");
    // Its centroid (PostGIS's), written to a station; that station, found by
    // its point.
    {
        use network_models::Station;
        use zeste::prelude::*;
        let db = state.db.clone();
        // (A model with both columns writes it with `.set(position,
        // shape.centroid())`: the railway's have them on two tables.)
        db.execute_sql(
            "UPDATE network_station SET position = (SELECT CAST(ST_Centroid(CAST(shape AS geometry)) AS geography) FROM network_region WHERE id = 1) WHERE id = 4",
            &[],
        )
        .await
        .unwrap();
        let at = db
            .first(&Query::<Station>::new().filter(Station::position().is_point(2.35, 48.85)))
            .await
            .unwrap();
        assert_eq!(
            at.map(|s| s.id),
            Some(Id::new(4)),
            "the centroid of the square around Paris"
        );
        let elsewhere = db
            .first(&Query::<Station>::new().filter(Station::position().is_point(2.35, 48.86)))
            .await
            .unwrap();
        assert!(elsewhere.is_none());
    }
    let (_, page) = send(&app, &state, "GET", "/regions?covers=2.3212,48.8412", None).await;
    assert_eq!(ids(&page, "id"), [json!(1)]);
    let (_, page) = send(&app, &state, "GET", "/regions?covers=-4.4794,48.3880", None).await;
    assert!(ids(&page, "id").is_empty());
    // A ring that is not closed is refused before the database sees it.
    let open =
        json!({ "type": "MultiPolygon", "coordinates": [[[[0, 0], [1, 0], [1, 1], [0, 1]]]] });
    let (status, body) = send(
        &app,
        &state,
        "PATCH",
        "/regions/2",
        Some(json!({ "shape": open })),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body["shape"][0].as_str().unwrap().contains("ring"),
        "{body}"
    );
    // Removed: null.
    let (_, region) = send(
        &app,
        &state,
        "PATCH",
        "/regions/1?include=shape",
        Some(json!({ "shape": null })),
    )
    .await;
    assert_eq!(region["shape"], Value::Null);
}
