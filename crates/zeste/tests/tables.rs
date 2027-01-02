//! A table people write (`zeste::table`), in a JSON column: written by the
//! API, refused with its mistake, described, and checked where it is
//! stored.
#![cfg(all(feature = "testing", feature = "table", feature = "i18n"))]

use std::collections::BTreeMap;

use serde_json::json;
use zeste::prelude::*;
use zeste::table::{Limits, Table};
use zeste::testing::Client;

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

/// The tables of a text, by number.
pub type Tables = BTreeMap<String, Table<Lang>>;

#[derive(Debug, Clone, Model)]
#[model(table = "tables_sheet")]
pub struct Sheet {
    pub id: i64,
    /// The sheet's only table.
    pub prices: Option<Json<Table>>,
    /// Those of its text.
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub tables: Json<Tables>,
}

#[zeste::serializer(model = Sheet, fields = all)]
pub struct SheetOut {}

// ANCHOR: limits
#[zeste::input(model = Sheet, fields = all)]
pub struct SheetIn {
    #[input(validate = small_enough)]
    pub tables: _,
}

fn small_enough(tables: &Json<Tables>) -> Result<(), String> {
    let most = Limits::new().rows(4).columns(3);
    tables.values().try_for_each(|table| most.check(table))
}
// ANCHOR_END: limits

#[derive(zeste::Resource)]
#[resource(model = Sheet, path = "sheets", out = SheetOut, input = SheetIn, actions)]
#[rule(anyone)]
pub struct SheetResource;

#[zeste::actions]
impl SheetResource {
    /// How many cells of a table sent are to be translated.
    #[action(POST)]
    pub async fn missing(
        _ctx: &zeste::api::Ctx,
        #[body] table: Table<Lang>,
    ) -> Result<usize, zeste::api::ApiError> {
        Ok(table.untranslated(Lang::En).count())
    }
}

fn app() -> zeste::Application {
    zeste::Application::new("Sheets", "1")
        .api(zeste::api::Api::new("sheets").resource::<SheetResource>())
}

async fn db(name: &str) -> Option<Db> {
    let db = zeste::testing::fresh_schema(&app(), name).await?;
    let table = zeste::schema::Table::of::<Sheet>();
    db.batch_execute(&zeste::schema::ddl(&[table]))
        .await
        .unwrap();
    Some(db)
}

#[tokio::test]
async fn a_table_is_written_and_refused() {
    let Some(db) = db("zeste_tables").await else {
        return;
    };
    let client = Client::new(&app(), &db);
    let sent = json!({
        "prices": {"head": 1, "rows": [["Produit", "Prix"], ["Savon", "3"]]},
        "tables": {"1": {
            "rows": [[{"fr": "Taux", "en": "Rate"}, ""], ["Min", "Max"]],
            "merges": [{"row": 0, "col": 0, "rows": 1, "cols": 2}],
        }},
    });
    let made = client.post("/sheets").json(&sent).await;
    let made = made.assert_status(201).json();
    assert_eq!(
        (&made["prices"], &made["tables"]),
        (&sent["prices"], &sent["tables"])
    );

    // Its mistake, where the table is: alone in its column, or in a map.
    let ragged = json!({"rows": [["a", "b"], ["c"]]});
    let why = json!(["The first row has 2 cells, row 2 has 1."]);
    for (body, said) in [
        (json!({"prices": ragged}), json!({"prices": why})),
        (
            json!({"tables": {"1": ragged}}),
            json!({"tables": {"1": why}}),
        ),
        (
            json!({"tables": {"1": {"rows": [["a", {"de": "b"}]]}}}),
            json!({"tables": {"1": {"rows": {"0": {"1": ["\"de\" is not one of fr, en, es."]}}}}}),
        ),
        (
            json!({"tables": {"1": {"rows": [["a"], ["b"], ["c"], ["d"], ["e"]]}}}),
            json!({"tables": ["5 rows: 4 at most."]}),
        ),
    ] {
        let refused = client.patch("/sheets/1").json(&body).await;
        assert_eq!(refused.assert_status(400).json(), said);
    }
    // An action's whole body.
    let asked = json!({"rows": [[{"fr": "Taux"}, "3"]]});
    let missing = client.post("/sheets/missing").json(&asked).await;
    assert_eq!(missing.assert_status(200).json(), json!(1));
    let refused = client.post("/sheets/missing").json(&ragged).await;
    assert_eq!(refused.assert_status(400).json(), json!({"detail": why[0]}));
}

/// A table written past the API: found by `zeste dbcheck`.
#[tokio::test]
async fn a_wrong_one_stored_is_found() {
    let Some(db) = db("zeste_tables_stored").await else {
        return;
    };
    db.batch_execute(
        r#"INSERT INTO tables_sheet (prices, tables) VALUES
           ('{"rows": [["a"]], "head": 2}', '{}'),
           (NULL, '{"1": {"rows": [["a"]]}}'),
           (NULL, '{"1": {"rows": [["a", "b"]], "columns": [{}]}}')"#,
    )
    .await
    .unwrap();
    let found = db
        .check_json(&[zeste::schema::Table::of::<Sheet>()], None)
        .await
        .unwrap();
    let found: Vec<String> = found.iter().map(ToString::to_string).collect();
    let found = found.join("\n");
    for said in [
        "2 header rows, 1 in all.",
        "The rows have 2 cells, the columns described are 1.",
    ] {
        assert!(found.contains(said), "{found}");
    }
    assert!(!found.contains(zeste::query::FOR_THE_CLIENT), "{found}");
    // A column of one table is asked whether it has one.
    let without = Query::<Sheet>::new().filter(Sheet::prices().is_null());
    assert_eq!(db.count(&without).await.unwrap(), 2);
}

#[test]
fn it_is_described() {
    let document = app().openapi();
    let schemas = &document["components"]["schemas"];
    assert_eq!(
        schemas["Table"]["properties"]["rows"]["items"]["items"],
        json!({"type": "string"})
    );
    let cell = &schemas["Cell_Lang"]["anyOf"][1]["properties"];
    assert_eq!(cell.as_object().unwrap().len(), 3, "{schemas}");
    assert_eq!(schemas["Table_Lang"]["required"], json!(["rows"]));
}
