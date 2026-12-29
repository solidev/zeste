//! Reading: a list's default answer, the fields selected (nested ones too),
//! computed values.

use super::*;

pub async fn list_default_response(_db: &Db, c: &impl Client) {
    let (status, body) = c.get("/stations?page_size=2").await;
    assert_eq!(status, 200);
    // Default ordering by name; the on-request fields are absent.
    assert_eq!(
        body,
        json!({
            "parameters": { "page": "page", "pagesize": "page_size" },
            "nav": { "size": 2, "page": 1, "next": 2, "prev": null, "count": 6, "pages": 3 },
            "results": [
                { "id": 3, "code": "BRE", "name": "Brest", "city": "Brest", "status": "open",
                  "platforms": 6, "services": ["wifi"], "opened": null, "opens_at": null, "region": 3,
                  "manager": null, "photo": null, "position": null,
                  "facilities": { "bike_places": 0, "languages": [], "step_free": null } },
                { "id": 6, "code": "MIL", "name": "Milano Centrale", "city": "Milano",
                  "status": "open", "platforms": 24, "services": ["lift"],
                  "opened": "1931-07-01", "opens_at": "06:15:30", "region": 5, "manager": null, "photo": null, "position": null,
                  "facilities": { "bike_places": 0, "languages": ["it", "en"], "step_free": false } },
            ],
        })
    );
}

pub async fn field_selection(_db: &Db, c: &impl Client) {
    // `fields`: those plus the mandatory id, code, name, status.
    let (_, body) = c.get("/stations?fields=city&page_size=1").await;
    assert_eq!(
        body["results"],
        json!([{ "id": 3, "code": "BRE", "name": "Brest", "city": "Brest", "status": "open" }])
    );
    // `omit` removes even a mandatory field.
    let (_, body) = c
        .get("/stations?fields=city&omit=name,status,code&page_size=1")
        .await;
    assert_eq!(body["results"], json!([{ "id": 3, "city": "Brest" }]));

    // `include` adds an on-request field to the default ones, loaded for
    // the whole page: here a nested object with its fixed fields.
    let (_, body) = c
        .get("/stations?include=region_details&omit=city,platforms,services,opened,opens_at,manager,photo,position,facilities&page_size=2")
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 3, "code": "BRE", "name": "Brest", "status": "open", "region": 3,
              "region_details": { "id": 3, "name": "Finistère" } },
            { "id": 6, "code": "MIL", "name": "Milano Centrale", "status": "open", "region": 5,
              "region_details": { "id": 5, "name": "Italia" } },
        ])
    );

    // A list of nested objects: the wagons of each train.
    let (_, body) = c
        .get_as(ALICE, "/trains?fields=wagons_details&omit=number")
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 2, "wagons_details": [
                { "id": 4, "position": 1, "kind": "freight", "capacity": 1000 },
                { "id": 5, "position": 2, "kind": "freight", "capacity": 500 },
            ]},
            { "id": 3, "wagons_details": [
                { "id": 6, "position": 1, "kind": "seats", "capacity": 50 },
            ]},
            { "id": 1, "wagons_details": [
                { "id": 1, "position": 1, "kind": "seats", "capacity": 4 },
                { "id": 2, "position": 2, "kind": "seats", "capacity": 2 },
                { "id": 3, "position": 3, "kind": "sleeper", "capacity": 2 },
            ]},
        ])
    );
    // A serializer another domain shares.
    let (_, body) = c.get_as(ALICE, "/trains/1?fields=depot_details").await;
    assert_eq!(
        body,
        json!({ "id": 1, "number": "TGV8601",
                "depot_details": { "id": 1, "code": "PAR", "name": "Paris Montparnasse" } })
    );

    let (status, body) = c.get("/stations?fields=name,nope").await;
    assert_eq!(status, 400);
    assert_eq!(body, json!({ "detail": "Unknown field(s): nope." }));

    // An alias is the fields it stands for; a name with a prefix too, once
    // however many: `region_name` and `region_code` bring `region_details`.
    let (_, body) = c
        .get("/stations/3?fields=departures,region_name,region_code&omit=code,name,status")
        .await;
    assert_eq!(
        body,
        json!({ "id": 3, "region_details": { "id": 3, "name": "Finistère" },
                "departures_count": 1, "planned_departures": 0 })
    );
    // A field's name is the field, not a prefix's match.
    let (_, body) = c
        .get("/stations/3?fields=region&omit=code,name,status")
        .await;
    assert_eq!(body, json!({ "id": 3, "region": 3 }));
    // In `omit`, an alias omits what it brings.
    let (_, body) = c
        .get("/stations/3?fields=departures_count,city&omit=departures,code,name,status")
        .await;
    assert_eq!(body, json!({ "id": 3, "city": "Brest" }));
    // It takes no selection.
    let (status, body) = c.get("/stations?fields=departures[id]").await;
    assert_eq!(status, 400);
    assert_eq!(
        body,
        json!({ "detail": "`departures` is an alias of `departures_count`, \
                           `planned_departures`: it takes no selection and no filters; \
                           give them to the field." })
    );
}

/// Inside a nested field: a selection with the top level's rules, filters,
/// ordering and search on a nested list, and what a user may read.
pub async fn nested_selection_and_filters(_db: &Db, c: &impl Client) {
    // A field the derive leaves out, allowed inside: `region_details[parent]`.
    let (_, body) = c
        .get("/stations?fields=region_details.parent&page_size=2")
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 3, "code": "BRE", "name": "Brest", "status": "open",
              "region_details": { "id": 3, "name": "Finistère", "parent": 2 } },
            { "id": 6, "code": "MIL", "name": "Milano Centrale", "status": "open",
              "region_details": { "id": 5, "name": "Italia", "parent": null } },
        ])
    );
    // A field the nested field does not allow is unknown there.
    let (status, body) = c.get("/stations?fields=region_details[name,nope]").await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body,
        json!({ "detail": "Unknown field(s): region_details.nope." })
    );

    // Filters on a nested list, then a selection inside.
    let (_, body) = c
        .get_as(
            ALICE,
            "/trains?fields=wagons_details(kind=freight)[kind]&omit=number",
        )
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 2, "wagons_details": [
                { "id": 4, "kind": "freight" }, { "id": 5, "kind": "freight" },
            ]},
            { "id": 3, "wagons_details": [] },
            { "id": 1, "wagons_details": [] },
        ])
    );
    // Ordering, search and a list filter, merged from two mentions.
    let (_, body) = c
        .get_as(
            ALICE,
            "/trains?fields=wagons_details(ordering=-capacity;search=s).capacity,\
             wagons_details(positions=1,2)&omit=number",
        )
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 2, "wagons_details": [] },
            { "id": 3, "wagons_details": [{ "id": 6, "capacity": 50 }] },
            { "id": 1, "wagons_details": [
                { "id": 1, "capacity": 4 }, { "id": 2, "capacity": 2 },
            ]},
        ])
    );
    // Errors name the path.
    for (uri, detail) in [
        (
            "/trains?fields=wagons_details(colour=red)",
            json!({ "detail": "Unknown filter(s) for `wagons_details`: colour." }),
        ),
        (
            "/trains?fields=wagons_details(kind=seats),wagons_details(kind=freight)",
            json!({ "detail": "`wagons_details`: the filter `kind` is given two values, `seats` and `freight`." }),
        ),
        (
            "/trains?fields=depot_details(code=BRE)",
            json!({ "detail": "`depot_details` takes no filters: only a nested list that names them does." }),
        ),
        (
            "/trains?fields=wagons_count(kind=seats)",
            json!({ "detail": "`wagons_count` takes no filters: only a nested list that names them does." }),
        ),
        (
            "/trains?fields=wagons_details[kind",
            json!({ "detail": "`fields`: a `]` is missing." }),
        ),
    ] {
        let (status, body) = c.get_as(ALICE, uri).await;
        assert_eq!((status, body), (400, detail), "{uri}");
    }
    let (status, body) = c
        .get_as(ALICE, "/trains?fields=wagons_details(positions=one)")
        .await;
    assert_eq!(status, 400, "{body}");
    assert!(body.get("wagons_details.positions").is_some(), "{body}");

    // `train` is staff only: absent for another user, wherever it is asked.
    let uri = "/trains/3?fields=wagons_details[train]";
    let (_, body) = c.get_as(ALICE, uri).await;
    assert_eq!(body["wagons_details"], json!([{ "id": 6 }]));
    let (_, body) = c.get_as(STAFF, uri).await;
    assert_eq!(body["wagons_details"], json!([{ "id": 6, "train": 3 }]));
}

pub async fn computed_values(db: &Db, c: &impl Client) {
    // Counts computed by the database for the page, only when asked; one
    // has a condition.
    let (status, body) = c
        .get("/stations?fields=id,departures_count,planned_departures&omit=code,name,status")
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["results"],
        json!([
            { "id": 3, "departures_count": 1, "planned_departures": 0 },
            { "id": 6, "departures_count": 0, "planned_departures": 0 },
            { "id": 1, "departures_count": 2, "planned_departures": 1 },
            { "id": 4, "departures_count": 0, "planned_departures": 0 },
            { "id": 2, "departures_count": 1, "planned_departures": 1 },
            { "id": 5, "departures_count": 0, "planned_departures": 0 },
        ])
    );
    let (_, body) = c.get("/stations/1").await;
    assert_eq!(body.get("departures_count"), None, "on request only");
    // The same expression orders the list; ties are closed by the id.
    assert_eq!(
        ids(c, "/stations?ordering=-departures").await,
        vec![1, 2, 3, 4, 5, 6]
    );

    // A field a parameter sends by default (`default_with = "near"`):
    // with `near`, `near_km` comes without being asked for; without it,
    // never (`optional`: no value, no key).
    db.batch_execute(
        "UPDATE network_station SET position = ST_SetSRID(ST_MakePoint(2.3212, 48.8412), 4326) WHERE id = 1;
         UPDATE network_station SET position = ST_SetSRID(ST_MakePoint(-1.6727, 48.1035), 4326) WHERE id = 2;",
    )
    .await
    .unwrap();
    let (status, body) = c.get("/stations?near=2.3212,48.8412,400&ordering=id").await;
    assert_eq!(status, 200, "{body}");
    let near: Vec<(i64, Option<i64>)> = body["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["id"].as_i64().unwrap(),
                s.get("near_km").and_then(|v| v.as_i64()),
            )
        })
        .collect();
    assert_eq!(near.len(), 2, "{body}");
    assert_eq!(near[0], (1, Some(0)));
    assert!(matches!(near[1], (2, Some(300..=320))), "{near:?}");
    let (_, body) = c
        .get("/stations?near=2.3212,48.8412,400&fields=id,name&ordering=id")
        .await;
    assert_eq!(body["results"][0].get("near_km"), None, "`fields` decides");
    let (_, body) = c.get("/stations?fields=id,near_km&ordering=id").await;
    assert_eq!(body["results"][0].get("near_km"), None, "no `near`, no key");

    // `skip_null`: no manager, no key (rather than `null`).
    let (_, body) = c
        .get("/stations?fields=id,manager_name&omit=code,name,status&ordering=id")
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 1, "manager_name": "sam" },
            { "id": 2, "manager_name": "sam" },
            { "id": 3 },
            { "id": 4 },
            { "id": 5 },
            { "id": 6 },
        ])
    );

    // A value computed in Rust for the whole page, by one query on the
    // tree of regions.
    let (_, body) = c
        .get("/stations?fields=id,region_path&omit=code,name,status&ordering=id")
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 1, "region_path": ["France"] },
            { "id": 2, "region_path": ["France", "Bretagne"] },
            { "id": 3, "region_path": ["France", "Bretagne", "Finistère"] },
            { "id": 4, "region_path": ["France", "Bretagne", "Finistère"] },
            { "id": 5, "region_path": ["France", "Occitanie"] },
            { "id": 6, "region_path": ["Italia"] },
        ])
    );

    // A sum with a condition, null where there is nothing to add.
    let (_, body) = c
        .get_as(
            ALICE,
            "/trains?fields=wagons_count,seats&omit=number&ordering=id",
        )
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 1, "wagons_count": 3, "seats": 8 },
            { "id": 2, "wagons_count": 2, "seats": null },
            { "id": 3, "wagons_count": 1, "seats": 50 },
        ])
    );
    // A relation another domain gives the journeys.
    let (_, body) = c
        .get("/journeys?fields=id,reservations_count&omit=code,status&ordering=id")
        .await;
    assert_eq!(
        body["results"],
        json!([
            { "id": 1, "reservations_count": 3 },
            { "id": 2, "reservations_count": 1 },
            { "id": 3, "reservations_count": 0 },
            { "id": 4, "reservations_count": 0 },
        ])
    );
}
