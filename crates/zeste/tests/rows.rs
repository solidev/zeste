//! `#[derive(Row)]`: the select list and the reading it writes, what it
//! sends (keys with their prefix) and how the OpenAPI document describes
//! it; read back from PostgreSQL when there is one.

use serde_json::json;
use zeste::prelude::*;

#[derive(Debug, Clone, Model)]
#[model(table = "rows_region", prefix = "reg")]
#[reverse(name = depots, model = Depot, fk = "region_id")]
pub struct Region {
    pub id: i64,
    pub name: String,
    #[fk(Region, name = parent, on_delete = set_null)]
    pub parent_id: Option<i64>,
}

#[derive(Debug, Clone, Model)]
#[model(table = "rows_depot", prefix = "dep")]
pub struct Depot {
    pub id: i64,
    /// The depot's code, as the staff says it.
    pub code: String,
    pub floors: Option<i32>,
    #[fk(Region)]
    pub region_id: i64,
    #[fk(Region, name = backup, on_delete = set_null)]
    pub backup_id: Option<i64>,
}

/// A depot as the map shows it.
#[derive(Debug, Row)]
#[row(of = Depot)]
pub struct DepotSheet {
    pub id: i64,
    pub code: String,
    pub floors: Option<i32>,
    #[row(from = region.id)]
    pub region: i64,
    #[row(from = region.name, name = "region_name")]
    pub region_label: String,
    #[row(from = backup.id)]
    pub backup: Option<i64>,
    /// Upper case, by the database.
    #[row(expr = Depot::code().upper())]
    pub shout: String,
    #[row(skip)]
    pub note: String,
}

#[derive(Debug, Row)]
#[row(of = Region)]
pub struct RegionCount {
    pub name: String,
    #[row(expr = Region::depots().rows().count())]
    pub depots: i64,
    #[row(expr = Region::depots().max(|d| d.floors()))]
    pub highest: Option<i32>,
    // The same, written on the region's path.
    #[row(expr = |r| r.depots().rows().count())]
    pub again: i64,
    #[row(expr = |r| r.name().upper())]
    pub shout: String,
}

/// A region, in a word.
#[derive(Debug, Row)]
#[row(of = Region)]
pub struct RegionBrief {
    pub id: i64,
    pub name: String,
}

/// A region, its parent, and its depots counted: nested in its turn.
#[derive(Debug, Row)]
#[row(of = Region)]
pub struct RegionPlace {
    pub id: i64,
    pub name: String,
    #[row(nested = parent)]
    pub parent: Option<RegionBrief>,
    #[row(expr = |r| r.depots().rows().count())]
    pub depots: i64,
    #[row(skip)]
    pub seen: bool,
}

/// A depot and where it is: rows nested, two levels deep.
#[derive(Debug, Row)]
#[row(of = Depot)]
pub struct DepotPlace {
    pub code: String,
    #[row(nested = region)]
    pub region: RegionPlace,
    #[row(nested = backup, name = "backup_region")]
    pub backup: Option<RegionBrief>,
    #[row(nested = region.parent)]
    pub grand: Option<RegionBrief>,
    pub floors: Option<i32>,
}

/// A depot, grouped by its region in Rust: the region is read, not sent.
#[derive(Debug, Row)]
#[row(of = Depot)]
pub struct DepotByRegion {
    #[row(hidden)]
    pub region_id: i64,
    pub code: String,
}

#[test]
fn a_hidden_field_is_read_and_not_sent() {
    let query: Query<Depot, DepotByRegion> = Query::<Depot>::new().select(DepotByRegion::columns());
    let sql = query.to_sql().unwrap().to_string();
    let select = sql.split(" FROM ").next().unwrap();
    assert!(select.contains("\"region_id\""), "{select}");
    assert!(select.contains("\"code\""), "{select}");
    let row = DepotByRegion {
        region_id: 7,
        code: "n1".into(),
    };
    assert_eq!(row.region_id, 7);
    assert_eq!(serde_json::to_value(&row).unwrap(), json!({ "code": "n1" }));
    let mut components = zeste::api::openapi::Components::default();
    let schema = <DepotByRegion as zeste::api::openapi::JsonSchema>::schema(&mut components);
    let schema = components.resolve(&schema).unwrap();
    assert_eq!(schema["required"], json!(["code"]));
    assert_eq!(
        schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["code"]
    );
}

fn sheet() -> DepotSheet {
    DepotSheet {
        id: 3,
        code: "n1".into(),
        floors: None,
        region: 7,
        region_label: "Nord".into(),
        backup: None,
        shout: "N1".into(),
        note: "seen".into(),
    }
}

#[test]
fn the_select_list_is_the_fields_in_their_order() {
    let query: Query<Depot, DepotSheet> = Query::<Depot>::new()
        .select(DepotSheet::columns())
        .filter(Depot::code().ne("x"));
    let sql = query.to_sql().unwrap().to_string();
    let select = sql.split(" FROM ").next().unwrap();
    // Seven columns: `note` is not read.
    assert_eq!(select.matches(", ").count(), 6, "{select}");
    let at = |part: &str| {
        select
            .find(part)
            .unwrap_or_else(|| panic!("{part} in {select}"))
    };
    assert!(at("\"code\"") < at("\"floors\""));
    assert!(at("\"floors\"") < at("upper("));
}

#[test]
fn keys_go_out_with_their_prefix() {
    let sent = serde_json::to_value(sheet()).unwrap();
    assert_eq!(
        sent,
        json!({
            "id": "dep_3",
            "code": "n1",
            "floors": null,
            "region": "reg_7",
            "region_name": "Nord",
            "backup": null,
            "shout": "N1",
            "note": "seen",
        })
    );
    // In the fields' order.
    let text = serde_json::to_string(&sheet()).unwrap();
    let names = [
        "id",
        "code",
        "floors",
        "region",
        "region_name",
        "backup",
        "shout",
        "note",
    ];
    let at: Vec<usize> = names
        .iter()
        .map(|n| text.find(&format!("\"{n}\":")).unwrap())
        .collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{text}");
}

#[test]
fn a_nested_row_is_read_through_its_relation() {
    let query = Query::<Depot>::new()
        .select(DepotPlace::columns())
        .order_by([Depot::id().asc()]);
    let sql = query.to_sql().unwrap().to_string();
    insta::assert_snapshot!(sql);
    assert_eq!(<DepotPlace as zeste::db::NestedRow>::WIDTH, 14);
}

#[test]
fn a_nested_row_is_sent_as_an_object() {
    let place = DepotPlace {
        code: "n1".into(),
        region: RegionPlace {
            id: 7,
            name: "Nord".into(),
            parent: Some(RegionBrief {
                id: 1,
                name: "France".into(),
            }),
            depots: 2,
            seen: false,
        },
        backup: None,
        grand: Some(RegionBrief {
            id: 1,
            name: "France".into(),
        }),
        floors: None,
    };
    assert_eq!(
        serde_json::to_value(&place).unwrap(),
        json!({
            "code": "n1",
            "region": {
                "id": "reg_7",
                "name": "Nord",
                "parent": {"id": "reg_1", "name": "France"},
                "depots": 2,
                "seen": false,
            },
            "backup_region": null,
            "grand": {"id": "reg_1", "name": "France"},
            "floors": null,
        })
    );
}

mod api {
    use serde_json::json;
    use zeste::api::{ApiError, Ctx};
    use zeste::prelude::*;
    use zeste::{Resource, Serializer, actions};

    use super::{Depot, DepotPlace, DepotSheet, Region, RegionBrief};

    #[derive(Debug, Clone, Serializer)]
    #[serializer(model = Depot)]
    pub struct DepotOut {
        #[field(mandatory)]
        pub id: Option<i64>,
    }

    #[derive(Resource)]
    #[resource(model = Depot, path = "depots", out = DepotOut, query = Query::new(), actions)]
    #[rule(anyone)]
    pub struct DepotResource;

    #[actions]
    impl DepotResource {
        /// The map's depots.
        #[action(GET)]
        pub async fn map(ctx: &Ctx) -> Result<Vec<DepotSheet>, ApiError> {
            Ok(ctx
                .db
                .rows(&Query::<Depot>::new().select(DepotSheet::columns()))
                .await?)
        }
    }

    #[test]
    fn an_action_answering_rows_is_documented() {
        let app = zeste::Application::new("rows", "1")
            .api(zeste::api::Api::new("depots").resource::<DepotResource>());
        let document = app.openapi();
        let paths: Vec<&String> = document["paths"].as_object().unwrap().keys().collect();
        let answer = &document["paths"]["/depots/map"]["get"]["responses"]["200"]["content"]["application/json"]
            ["schema"];
        assert_eq!(
            answer["items"]["$ref"], "#/components/schemas/DepotSheet",
            "{paths:?} {}",
            document["paths"]["/depots/map"]
        );
        let schema = &document["components"]["schemas"]["DepotSheet"];
        assert_eq!(schema["description"], "A depot as the map shows it.");
        assert_eq!(schema["required"].as_array().unwrap().len(), 8);
        let field = |name: &str| &schema["properties"][name];
        assert_eq!(field("id")["pattern"], "^dep_");
        assert_eq!(field("region")["pattern"], "^reg_");
        assert_eq!(field("backup")["type"], json!(["string", "null"]));
        assert_eq!(
            field("code")["description"],
            "The depot's code, as the staff says it."
        );
        assert_eq!(
            field("shout")["description"],
            "Upper case, by the database."
        );
        assert_eq!(field("floors")["type"], json!(["integer", "null"]));
        assert!(field("region_label").is_null());
        assert_eq!(field("region_name")["type"], "string");
    }

    #[derive(Resource)]
    #[resource(model = Depot, path = "places", out = DepotOut, query = Query::new(), actions)]
    #[rule(anyone)]
    pub struct PlaceResource;

    #[actions]
    impl PlaceResource {
        /// Where the depots are.
        #[action(GET)]
        pub async fn places(ctx: &Ctx) -> Result<Vec<DepotPlace>, ApiError> {
            Ok(ctx
                .db
                .rows(&Query::<Depot>::new().select(DepotPlace::columns()))
                .await?)
        }

        /// The regions, in a word.
        #[action(GET)]
        pub async fn regions(ctx: &Ctx) -> Result<Vec<RegionBrief>, ApiError> {
            Ok(ctx
                .db
                .rows(&Query::<Region>::new().select(RegionBrief::columns()))
                .await?)
        }
    }

    #[test]
    fn a_nested_row_is_a_component_of_its_own() {
        let app = zeste::Application::new("rows", "1")
            .api(zeste::api::Api::new("places").resource::<PlaceResource>());
        let document = app.openapi();
        let schemas = &document["components"]["schemas"];
        let place = &schemas["DepotPlace"]["properties"];
        assert_eq!(place["region"]["$ref"], "#/components/schemas/RegionPlace");
        assert_eq!(
            place["backup_region"],
            json!({"anyOf": [{"$ref": "#/components/schemas/RegionBrief"}, {"type": "null"}]})
        );
        let region = &schemas["RegionPlace"];
        assert_eq!(
            region["properties"]["parent"]["anyOf"][0]["$ref"],
            "#/components/schemas/RegionBrief"
        );
        assert_eq!(region["properties"]["id"]["pattern"], "^reg_");
        // One `RegionBrief`, shared by the two answers and the nested rows.
        assert_eq!(
            schemas["RegionBrief"]["properties"]["id"]["pattern"],
            "^reg_"
        );
        assert_eq!(
            document["paths"]["/places/regions"]["get"]["responses"]["200"]["content"]["application/json"]
                ["schema"]["items"]["$ref"],
            "#/components/schemas/RegionBrief"
        );
    }
}

#[tokio::test]
async fn read_back() {
    let Some(url) = zeste::db::testing::database_url() else {
        return;
    };
    let db = Db::connect_fresh_schema(&url, "zeste_rows").await.unwrap();
    db.batch_execute(&zeste::schema::ddl(&[
        zeste::schema::Table::of::<Region>(),
        zeste::schema::Table::of::<Depot>(),
    ]))
    .await
    .unwrap();
    db.batch_execute(
        "INSERT INTO rows_region (id, name) VALUES (7, 'Nord'), (8, 'Sud');
         INSERT INTO rows_depot (id, code, floors, region_id, backup_id)
         VALUES (3, 'n1', NULL, 7, NULL), (4, 'n2', 2, 7, 8);",
    )
    .await
    .unwrap();

    let query = Query::<Depot>::new()
        .select(DepotSheet::columns())
        .order_by([Depot::id().asc()]);
    let mut sheets = db.rows(&query).await.unwrap();
    sheets[0].note = "seen".into();
    assert_eq!(
        serde_json::to_value(&sheets[0]).unwrap(),
        serde_json::to_value(sheet()).unwrap()
    );
    assert_eq!(sheets[1].backup, Some(8));
    // A hidden field read back.
    let grouped = db
        .rows(
            &Query::<Depot>::new()
                .select(DepotByRegion::columns())
                .order_by([Depot::id().asc()]),
        )
        .await
        .unwrap();
    assert_eq!(grouped[1].region_id, 7);
    assert_eq!(
        serde_json::to_value(&grouped[1]).unwrap(),
        json!({ "code": "n2" })
    );
    assert_eq!(sheets[1].floors, Some(2));
    assert_eq!(sheets[1].note, "");

    // Aggregates, grouped as a tuple's would be.
    let counts = Query::<Region>::new()
        .select(RegionCount::columns())
        .order_by([Region::id().asc()]);
    let counts: Vec<RegionCount> = db.rows(&counts.into_select()).await.unwrap();
    assert_eq!(
        counts
            .iter()
            .map(|c| (
                c.name.as_str(),
                c.depots,
                c.highest,
                c.again,
                c.shout.as_str()
            ))
            .collect::<Vec<_>>(),
        [("Nord", 2, Some(2), 2, "NORD"), ("Sud", 0, None, 0, "SUD")]
    );

    // Nested rows: Nord's parent is France; Sud has none, and is depot
    // n2's backup.
    db.batch_execute(
        "INSERT INTO rows_region (id, name) VALUES (1, 'France');
         UPDATE rows_region SET parent_id = 1 WHERE id = 7;",
    )
    .await
    .unwrap();
    let places = db
        .rows(
            &Query::<Depot>::new()
                .select(DepotPlace::columns())
                .order_by([Depot::id().asc()]),
        )
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(&places).unwrap(),
        json!([
            {
                "code": "n1",
                "region": {
                    "id": "reg_7",
                    "name": "Nord",
                    "parent": {"id": "reg_1", "name": "France"},
                    "depots": 2,
                    "seen": false,
                },
                "backup_region": null,
                "grand": {"id": "reg_1", "name": "France"},
                "floors": null,
            },
            {
                "code": "n2",
                "region": {
                    "id": "reg_7",
                    "name": "Nord",
                    "parent": {"id": "reg_1", "name": "France"},
                    "depots": 2,
                    "seen": false,
                },
                "backup_region": {"id": "reg_8", "name": "Sud"},
                "grand": {"id": "reg_1", "name": "France"},
                "floors": 2,
            },
        ])
    );
    // A row nested at the top: Sud has no parent, its `None`.
    let regions = db
        .rows(
            &Query::<Region>::new()
                .select(RegionPlace::columns())
                .order_by([Region::id().asc()]),
        )
        .await
        .unwrap();
    assert_eq!(
        regions
            .iter()
            .map(|r| (
                r.name.as_str(),
                r.parent.as_ref().map(|p| p.name.as_str()),
                r.depots
            ))
            .collect::<Vec<_>>(),
        [
            ("France", None, 0),
            ("Nord", Some("France"), 2),
            ("Sud", None, 0)
        ]
    );
}
