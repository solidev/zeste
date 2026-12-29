//! Filters, search and ordering, pagination, a retrieve.

use super::*;

pub async fn filters(_db: &Db, c: &impl Client) {
    assert_eq!(ids(c, "/stations?status=closed").await, vec![4]);
    assert_eq!(ids(c, "/stations?city=Paris").await, vec![1]);
    // A code's start, case-sensitive (`LIKE 'term%'`).
    assert_eq!(ids(c, "/stations?code__startswith=RE").await, vec![2]);
    assert_eq!(
        ids(c, "/stations?code__startswith=re").await,
        Vec::<i64>::new()
    );
    // An array column: every value asked for.
    assert_eq!(ids(c, "/stations?services=wifi").await, vec![3, 1, 2, 5]);
    assert_eq!(ids(c, "/stations?services=wifi,bikes").await, vec![1, 5]);
    // At least one of them (`&&`): Milano's lift, Toulouse's bikes.
    assert_eq!(
        ids(c, "/stations?any_service=bikes,lift").await,
        vec![6, 1, 2, 5]
    );
    assert_eq!(ids(c, "/stations?min_platforms=13").await, vec![6, 1, 5]);
    // A key of a typed JSON column: a list, one of the languages at least
    // (a containment at the column's root per language).
    assert_eq!(ids(c, "/stations?language=en").await, vec![6, 1]);
    assert_eq!(ids(c, "/stations?language=br,it").await, vec![6, 2]);
    // A number, its default where a row lacks it (`#[serde(default)]`).
    assert_eq!(ids(c, "/stations?min_bike_places=50").await, vec![1]);
    assert_eq!(ids(c, "/stations?min_bike_places=0").await.len(), 6);
    let by_bikes = ids(c, "/stations?ordering=-facilities__bike_places").await;
    assert_eq!(by_bikes[..2], [1, 2]);
    // A region and everything below it: a recursive query.
    assert_eq!(ids(c, "/stations?region=2").await, vec![3, 4, 2]);
    assert_eq!(ids(c, "/stations?in=1").await, vec![3, 1, 4, 2, 5], "alias");
    assert_eq!(ids(c, "/stations?region=5").await, vec![6]);
    // A sub-query on a model of another domain.
    assert_eq!(ids(c, "/stations?has_departures=true").await, vec![3, 1, 2]);
    assert_eq!(ids(c, "/stations?has_departures=0").await, vec![6, 4, 5]);
    // Filters add up.
    assert_eq!(
        ids(c, "/stations?region=1&services=wifi&has_departures=false").await,
        vec![5]
    );
    // Empty values and unknown parameters are ignored.
    assert_eq!(
        ids(c, "/stations?status=&region=&whatever=1").await.len(),
        6
    );
    // An unreadable boolean leaves the filter off.
    assert_eq!(ids(c, "/stations?has_departures=maybe").await.len(), 6);
    let (status, body) = c.get("/stations?region=abc").await;
    assert_eq!(status, 400);
    assert_eq!(body, json!({ "region": ["Enter a number."] }));

    // A list of values, and a day.
    assert_eq!(ids(c, "/journeys?status=planned").await, vec![1, 2]);
    assert_eq!(
        ids(c, "/journeys?status=planned,arrived").await,
        vec![3, 1, 2]
    );
    assert_eq!(ids(c, "/journeys?day=2030-05-01").await, vec![1, 2]);
    assert_eq!(ids(c, "/journeys?day=2030-05-02").await, vec![4]);
    let (status, body) = c.get("/journeys?day=2030-13-01").await;
    assert_eq!(status, 400);
    assert_eq!(body, json!({ "day": ["Expected a date as YYYY-MM-DD."] }));
    assert_eq!(ids(c, "/journeys?origin=1").await, vec![1, 4]);
    // An interval through a relation to many, in either form.
    assert_eq!(ids(c, "/journeys?dwell_ge=PT2M").await, vec![1, 2]);
    assert_eq!(ids(c, "/journeys?dwell_ge=00:10:00").await, vec![2]);
    let (status, body) = c.get("/journeys?dwell_ge=long").await;
    assert_eq!(status, 400);
    assert_eq!(body, json!({ "dwell_ge": ["Enter a valid duration."] }));
    // A part of a date as a filter's path.
    assert_eq!(ids(c, "/journeys?year=2030").await, vec![3, 1, 2, 4]);
    assert_eq!(ids(c, "/journeys?year=2031").await, Vec::<i64>::new());
    let (status, body) = c.get("/journeys?year=soon").await;
    assert_eq!(status, 400);
    assert_eq!(body, json!({ "year": ["Enter a number."] }));
    // Through a many relation: a journey is listed once, however many of
    // its stops match.
    assert_eq!(ids(c, "/journeys?through=2").await, vec![3, 1, 2]);
    assert_eq!(ids(c, "/journeys?through=1,2,3").await, vec![3, 1, 2, 4]);
    assert_eq!(
        ids(c, "/journeys?through=6&status=planned").await,
        Vec::<i64>::new()
    );
    let (status, body) = c.get("/journeys?day=tomorrow").await;
    assert_eq!(status, 400, "{body}");
    // A refused parameter (`#[filterset(refuse(line))]`): a 400 that
    // names it, where an unknown one is ignored; sent empty, ignored too.
    let (status, body) = c.get_as(ALICE, "/trains?line=1&kind=tgv").await;
    assert_eq!(status, 400);
    assert_eq!(body, json!({ "line": ["This filter is not supported."] }));
    assert_eq!(c.get_as(ALICE, "/trains?line=").await.0, 200);
}

pub async fn search_and_ordering(db: &Db, c: &impl Client) {
    db.batch_execute(
        "INSERT INTO network_station (id, code, name, city, region_id) VALUES
             (7, 'ZQX', 'Gare de l''Équateur', 'Nulle-Part', 4),
             (8, 'BIO', '100%_bio',            'Nulle-Part', 4);",
    )
    .await
    .unwrap();

    assert_eq!(ids(c, "/stations?search=RENNES").await, vec![2], "case");
    assert_eq!(
        ids(c, "/stations?search=gare%20equateur").await,
        vec![7],
        "accents"
    );
    assert_eq!(ids(c, "/stations?search=%C3%A9quateur").await, vec![7]);
    // The code is searched from its start only.
    assert_eq!(ids(c, "/stations?search=ZQ").await, vec![7]);
    assert_eq!(ids(c, "/stations?search=QX").await, Vec::<i64>::new());
    // Every term must match.
    assert_eq!(
        ids(c, "/stations?search=rennes%20brest").await,
        Vec::<i64>::new()
    );
    assert_eq!(ids(c, "/stations?search=ren,rennes").await, vec![2]);
    // `%` and `_` are plain characters.
    assert_eq!(ids(c, "/stations?search=%25").await, vec![8]);
    assert_eq!(ids(c, "/stations?search=_").await, vec![8]);
    // A region's name, or an ancestor's: the tree search. By name, the
    // stations of Bretagne and Finistère; of France, all but Milano.
    assert_eq!(ids(c, "/stations?search=bretagne").await, vec![3, 4, 2]);
    assert_eq!(
        ids(c, "/stations?search=france").await,
        vec![8, 3, 7, 1, 4, 2, 5]
    );
    assert_eq!(ids(c, "/stations?search=occitanie").await, vec![8, 7, 5]);
    assert_eq!(ids(c, "/stations?search=rennes%20bretagne").await, vec![2]);
    // A tree lookup: France and the regions one level below, not Finistère.
    assert_eq!(
        ids(c, "/stations?regions_under=1").await,
        vec![8, 7, 1, 2, 5]
    );
    assert_eq!(ids(c, "/stations?regions_under=3,5").await, vec![3, 6, 4]);

    assert_eq!(
        ids(c, "/stations?ordering=-id").await,
        vec![8, 7, 6, 5, 4, 3, 2, 1]
    );
    assert_eq!(
        ids(c, "/stations?ordering=code").await,
        vec![8, 3, 6, 1, 4, 2, 5, 7]
    );
    assert_eq!(
        ids(c, "/stations?ordering=-platforms").await,
        vec![1, 6, 5, 2, 3, 4, 7, 8]
    );
    // Not in the whitelist: the default ordering (name) applies.
    assert_eq!(
        ids(c, "/stations?ordering=city").await,
        ids(c, "/stations").await
    );
    // The journeys' own default: by departure.
    assert_eq!(ids(c, "/journeys").await, vec![3, 1, 2, 4]);
    assert_eq!(ids(c, "/journeys?search=j2").await, vec![2]);
}

pub async fn pagination(_db: &Db, c: &impl Client) {
    let (_, body) = c.get("/stations?page_size=4").await;
    assert_eq!(
        body["nav"],
        json!({ "size": 4, "page": 1, "next": 2, "prev": null, "count": 6, "pages": 2 })
    );
    assert_eq!(ids(c, "/stations?page_size=4").await, vec![3, 6, 1, 4]);
    let (_, body) = c.get("/stations?page_size=4&page=2").await;
    assert_eq!(
        body["nav"],
        json!({ "size": 4, "page": 2, "next": null, "prev": 1, "count": 6, "pages": 2 })
    );
    assert_eq!(ids(c, "/stations?page_size=4&page=2").await, vec![2, 5]);
    assert_eq!(ids(c, "/stations?page_size=4&page=last").await, vec![2, 5]);

    // A page that does not exist: page 1, not a 404.
    let (status, body) = c.get("/stations?page_size=4&page=9").await;
    assert_eq!(status, 200);
    assert_eq!(body["nav"]["page"], json!(1));

    // The count follows the filters; an empty result is one empty page.
    let (_, body) = c.get("/stations?city=Atlantis").await;
    assert_eq!(
        body["nav"],
        json!({ "size": 100, "page": 1, "next": null, "prev": null, "count": 0, "pages": 1 })
    );
    assert_eq!(body["results"], json!([]));

    // Pages do not overlap when the ordering column has ties.
    let first = ids(c, "/stations?ordering=departures&page_size=3").await;
    let second = ids(c, "/stations?ordering=departures&page_size=3&page=2").await;
    let mut all = [first, second].concat();
    all.sort();
    assert_eq!(all, vec![1, 2, 3, 4, 5, 6]);
}

pub async fn retrieve(_db: &Db, c: &impl Client) {
    let (status, body) = c.get("/stations/2").await;
    assert_eq!(status, 200);
    assert_eq!(
        body,
        json!({ "id": 2, "code": "REN", "name": "Rennes", "city": "Rennes", "status": "open",
                "platforms": 10, "services": ["wifi", "lift"], "opened": "1857-04-26",
                "opens_at": "05:30:00", "region": 2, "manager": 2, "photo": null, "position": null,
                "facilities": { "bike_places": 40, "languages": ["fr", "br"], "step_free": null } })
    );
    let (_, body) = c
        .get("/journeys/1?fields=stops_details,origin_details,destination_details")
        .await;
    assert_eq!(
        body,
        json!({
            "id": 1, "code": "J100", "status": "planned",
            "origin_details": { "id": 1, "code": "PAR", "name": "Paris Montparnasse" },
            "destination_details": { "id": 3, "code": "BRE", "name": "Brest" },
            "stops_details": [
                { "id": 1, "station": 2, "rank": 1, "arrives_at": "2030-05-01T10:00:00Z",
                  "dwell": "PT2M" },
            ],
        })
    );
    // An interval computed by the database, and a conditional value.
    let (_, body) = c.get("/journeys/2?fields=duration").await;
    assert_eq!(body["duration"], json!("PT10H"));
    let (_, body) = c.get("/stations?fields=size&ordering=code").await;
    let sizes: Vec<&Value> = body["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["size"])
        .collect();
    assert_eq!(
        sizes,
        [
            &json!("small"),
            &json!("large"),
            &json!("large"),
            &json!("small"),
            &json!("medium"),
            &json!("medium")
        ]
    );
    for uri in ["/stations/99", "/stations/abc"] {
        let (status, body) = c.get(uri).await;
        assert_eq!(status, 404, "{uri}");
        assert_eq!(body, json!({ "detail": "Not found." }));
    }
}
