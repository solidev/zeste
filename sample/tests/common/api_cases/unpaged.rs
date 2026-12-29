//! A list without pagination: the regions, a tree a front reads whole
//! (`pagination = none, max_rows = 500`). A bare array, filtered, ordered,
//! its fields chosen as any list; beyond its `max_rows`, a 400 (a test
//! resource on the same table, 2 at most, served beside the railway).

use sample::api::network::regions::{RegionFilters, RegionOut};
use sample::network::Region;
use zeste::Resource;

use super::*;

/// The regions, 2 at most: an unfiltered list is refused.
#[derive(Resource)]
#[resource(
    model = Region,
    path = "few_regions",
    out = RegionOut,
    filters = RegionFilters,
    pagination = none,
    max_rows = 2
)]
#[rule(anyone)]
#[ordering(by(id, name), default("id"))]
pub struct FewRegions;

/// The railway, and the regions 2 at most.
pub fn with_few_regions() -> zeste::Application {
    sample::app().api(zeste::api::Api::new("unpaged").resource::<FewRegions>())
}

/// The ids of a bare array.
fn array_ids(uri: &str, status: u16, body: &Value) -> Vec<i64> {
    assert_eq!(status, 200, "{uri}: {body}");
    body.as_array()
        .unwrap_or_else(|| panic!("{uri}: not an array: {body}"))
        .iter()
        .map(|r| r["id"].as_i64().expect("id"))
        .collect()
}

/// `/regions`: an array, filtered, ordered, its fields chosen; the
/// pagination's parameters ignored.
pub async fn a_list_without_pagination(_db: &Db, c: &impl Client) {
    let ids = async |uri: &str| {
        let (status, body) = c.get(uri).await;
        array_ids(uri, status, &body)
    };
    assert_eq!(ids("/regions").await, [1, 2, 3, 4, 5]);
    assert_eq!(ids("/regions?ordering=name").await, [2, 3, 1, 5, 4]);
    assert_eq!(ids("/regions?page=2&page_size=2").await, [1, 2, 3, 4, 5]);
    // The seed draws no outline: no region covers a point.
    assert_eq!(ids("/regions?covers=2.3212,48.8412").await, [0; 0]);
    // `name` is mandatory: always there.
    let (_, body) = c.get("/regions?fields=id").await;
    assert_eq!(body[0], json!({ "id": 1, "name": "France" }));
}

/// `/few_regions`: more rows than its `max_rows` is a 400, which says how
/// many; filtered under it, the rows.
pub async fn beyond_max_rows_a_400(_db: &Db, c: &impl Client) {
    let (status, body) = c.get("/few_regions").await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(
        body["detail"],
        "5 rows: more than this list answers (2). Filter it."
    );
    // The seed draws no outline: filtered by a point, none.
    let uri = "/few_regions?covers=2.3212,48.8412";
    let (status, body) = c.get(uri).await;
    assert_eq!(array_ids(uri, status, &body), [0; 0]);
}
