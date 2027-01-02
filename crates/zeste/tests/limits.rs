//! What a body's texts and numbers may be (`#[schema(max_length = ..,
//! format = "email")]`): written in the schema, and held when an action's
//! `#[body]`, or a `Json<T>` column of an input, is read; `dbcheck` finds
//! the rows written before.
#![cfg(feature = "testing")]

use serde_json::{Value, json};
use zeste::api::openapi::{Components, JsonSchema, Mistakes};
use zeste::api::{Api, ApiError, Ctx};
use zeste::prelude::*;
use zeste::testing::Client;
use zeste::{Application, Resource, endpoint};

// ANCHOR: body
/// A quotation asked for from the site.
#[zeste::json]
#[derive(Debug, Clone, Default)]
pub struct Asked {
    #[schema(max_length = 80, min_length = 2)]
    pub name: String,
    #[schema(max_length = 254, format = "email")]
    pub email: String,
    #[schema(format = "uri")]
    pub site: Option<String>,
    /// What each guest will pay.
    #[schema(min = 0, max = 100_000, format = "money-cents")]
    pub budget: i64,
    /// Each tag is held to it.
    #[schema(max_length = 5)]
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub lines: Vec<Line>,
}

#[zeste::json]
#[derive(Debug, Clone, Default)]
pub struct Line {
    #[schema(max_length = 10)]
    pub label: String,
    #[schema(min = 0.5)]
    pub weight: f64,
}

/// Asks for a quotation.
#[endpoint(POST, path = "asked", rule(anyone))]
pub async fn ask(_ctx: &Ctx, #[body] asked: Asked) -> Result<String, ApiError> {
    Ok(asked.name)
}
// ANCHOR_END: body

#[derive(Debug, Clone, Model)]
#[model(table = "lim_request")]
pub struct Request {
    pub id: i64,
    pub asked: Json<Asked>,
}

#[zeste::serializer(model = Request, fields = all)]
pub struct RequestOut;
#[zeste::input(model = Request, fields = all)]
pub struct RequestIn;

#[derive(Resource)]
#[resource(model = Request, path = "requests", out = RequestOut, input = RequestIn)]
#[rule(anyone)]
pub struct Requests;

fn app() -> Application {
    Application::new("Limits", "1")
        .api(Api::new("asks").resource::<Requests>())
        .endpoint(ask)
}

async fn client(schema: &str) -> Option<(Client, Db)> {
    let app = app();
    let db = zeste::testing::fresh_schema(&app, schema).await?;
    db.batch_execute(&zeste::schema::ddl(
        &[zeste::schema::Table::of::<Request>()],
    ))
    .await
    .unwrap();
    Some((Client::new(&app, &db), db))
}

fn good() -> Value {
    json!({"name": "Jo", "email": "jo@example.org", "site": null, "budget": 1250})
}

/// `good()` with what `wrong` says, and the errors it gives.
fn wrong() -> (Value, Value) {
    let body = json!({
        "name": "J",
        "email": "jo",
        "site": "javascript:alert(1)",
        "budget": -1,
        "tags": ["short", "too long"],
        "lines": [{"label": "ok", "weight": 1}, {"label": "a label too long", "weight": 0.25}],
    });
    let errors = json!({
        "name": ["Ensure this field has at least 2 characters."],
        "email": ["Enter a valid email address."],
        "site": ["Enter a valid URL."],
        "budget": ["Ensure this value is greater than or equal to 0."],
        "tags": {"1": ["Ensure this field has no more than 5 characters."]},
        "lines": {"1": {
            "label": ["Ensure this field has no more than 10 characters."],
            "weight": ["Ensure this value is greater than or equal to 0.5."],
        }},
    });
    (body, errors)
}

#[test]
fn the_schema_says_them() {
    let document = app().openapi();
    let asked = &document["components"]["schemas"]["Asked"]["properties"];
    assert_eq!(
        asked["name"],
        json!({"type": "string", "maxLength": 80, "minLength": 2})
    );
    assert_eq!(asked["site"]["format"], "uri");
    assert_eq!(
        asked["budget"],
        json!({
            "type": "integer", "minimum": 0, "maximum": 100_000, "format": "money-cents",
            "description": "What each guest will pay.",
        })
    );
    assert_eq!(
        asked["tags"]["items"],
        json!({"type": "string", "maxLength": 5})
    );
}

#[tokio::test]
async fn an_action_s_body_is_held_to_them() {
    let Some((client, _)) = client("limits_body").await else {
        return;
    };
    let answer = client.post("/asked").json(&good()).await;
    assert_eq!(answer.status(), 200);
    let (body, errors) = wrong();
    let answer = client.post("/asked").json(&body).await;
    assert_eq!((answer.status(), answer.json()), (400, errors));
    // With a value of another type: both are said.
    let mut body = good();
    body["budget"] = json!("a lot");
    body["name"] = json!("J");
    let answer = client.post("/asked").json(&body).await;
    assert_eq!(
        answer.json(),
        json!({
            "name": ["Ensure this field has at least 2 characters."],
            "budget": ["A valid integer is required."],
        })
    );
}

#[tokio::test]
async fn a_json_column_is_held_to_them_and_dbcheck_finds_older_rows() {
    let Some((client, db)) = client("limits_json").await else {
        return;
    };
    let answer = client
        .post("/requests")
        .json(&json!({"asked": good()}))
        .await;
    assert_eq!(answer.status(), 201);
    let (body, errors) = wrong();
    let answer = client.post("/requests").json(&json!({"asked": body})).await;
    assert_eq!(
        (answer.status(), answer.json()),
        (400, json!({ "asked": errors }))
    );
    let tables = [zeste::schema::Table::of::<Request>()];
    assert!(db.check_json(&tables, None).await.unwrap().is_empty());
    db.batch_execute(
        r#"INSERT INTO lim_request (asked) VALUES
           ('{"name": "Jo", "email": "jo@example.org", "budget": 1,
              "lines": [{"label": "a label too long", "weight": 1}]}')"#,
    )
    .await
    .unwrap();
    let found = db.check_json(&tables, None).await.unwrap();
    assert_eq!(
        found[0].reasons,
        [(
            "lines[].label".to_owned(),
            "Ensure this field has no more than 10 characters.".to_owned(),
            1,
            vec!["2".to_owned()]
        )]
    );
}

/// What `T`'s limits refuse of `sent`.
fn refused<T: JsonSchema>(sent: Value) -> Vec<(String, String)> {
    let mut mistakes = Mistakes::default();
    T::check(&sent, &mut mistakes);
    mistakes.flat()
}

const LONG: &str = "Ensure this field has no more than 3 characters.";

/// serde's shapes: names, aliases, flattened and skipped fields, a struct
/// read from a list, enums by their tag.
#[test]
fn the_body_is_walked_as_serde_reads_it() {
    #[derive(serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
    #[serde(rename_all = "camelCase")]
    struct Names {
        #[serde(alias = "old")]
        #[schema(max_length = 3)]
        first_name: String,
        #[serde(skip_deserializing)]
        #[schema(max_length = 3)]
        told: String,
        #[serde(flatten)]
        code: Code,
    }
    #[derive(serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
    struct Code {
        #[schema(max_length = 3)]
        code: String,
    }
    let at = |path: &str| vec![(path.to_owned(), LONG.to_owned())];
    assert_eq!(
        refused::<Names>(json!({"firstName": "long", "told": "long", "code": "abc"})),
        at("firstName")
    );
    assert_eq!(refused::<Names>(json!({"old": "long"})), at("old"));
    assert_eq!(refused::<Names>(json!({"code": "long"})), at("code"));
    assert_eq!(refused::<Code>(json!(["long"])), at("code"));

    /// A text of its own.
    #[derive(serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
    struct Short(#[schema(max_length = 3)] String);
    assert_eq!(refused::<Vec<Short>>(json!(["ok", "long"])), at("1"));
    assert_eq!(
        refused::<std::collections::BTreeMap<String, Short>>(json!({"a": "long"})),
        at("a")
    );
    assert_eq!(refused::<(i64, Short)>(json!([1, "long"])), at("1"));
    assert!(refused::<Option<Short>>(json!(null)).is_empty());

    #[derive(serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
    enum Outside {
        One(Short),
        Many { codes: Vec<Short> },
        Pair(i64, Short),
    }
    assert_eq!(refused::<Outside>(json!({"One": "long"})), at("One"));
    assert_eq!(
        refused::<Outside>(json!({"Many": {"codes": ["long"]}})),
        at("Many.codes.0")
    );
    assert_eq!(
        refused::<Outside>(json!({"Pair": [1, "long"]})),
        at("Pair.1")
    );

    #[derive(serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
    #[serde(tag = "kind", rename_all = "lowercase")]
    enum Inside {
        Text {
            #[schema(max_length = 3)]
            value: String,
        },
        Free {
            value: String,
        },
    }
    assert_eq!(
        refused::<Inside>(json!({"kind": "text", "value": "long"})),
        at("value")
    );
    assert!(refused::<Inside>(json!({"kind": "free", "value": "long"})).is_empty());

    #[derive(serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
    #[serde(tag = "kind", content = "data")]
    enum Beside {
        Text(Short),
    }
    assert_eq!(
        refused::<Beside>(json!({"kind": "Text", "data": "long"})),
        at("data")
    );
}

/// A type that holds itself is walked as deep as the body.
#[test]
fn a_tree() {
    #[derive(serde::Serialize, serde::Deserialize, zeste::JsonSchema)]
    struct Node<'a, T> {
        #[schema(max_length = 3)]
        name: std::borrow::Cow<'a, str>,
        held: T,
        below: Vec<Node<'a, T>>,
    }
    assert_eq!(
        refused::<Node<'_, i64>>(
            json!({"name": "a", "held": 1, "below": [{"name": "long", "held": 1, "below": []}]})
        ),
        [("below.0.name".to_owned(), LONG.to_owned())]
    );
    let _ = <Node<'_, i64> as JsonSchema>::schema(&mut Components::default());
}

/// A column says its format once: the input and the output take it.
mod columns {
    use super::*;

    // ANCHOR: column
    #[derive(Debug, Clone, Model)]
    #[model(table = "lim_bill")]
    pub struct Bill {
        pub id: BillId,
        #[column(max_length = 254, format = "email")]
        pub sent_to: String,
        /// The total, taxes included.
        #[column(format = "money-cents")]
        pub total: i64,
        #[column(format = "email")]
        pub copies: Vec<String>,
        #[column(format = "uri", db_default = "''")]
        pub page: String,
        #[column(format = "money-cents")]
        pub paid: Option<i64>,
    }

    #[zeste::serializer(model = Bill, fields = all)]
    pub struct BillOut {
        /// What is left to pay.
        #[computed(loader = left, key = id, format = "money-cents")]
        pub left: Option<i64>,
    }

    #[zeste::input(model = Bill, fields = all)]
    pub struct BillIn;
    // ANCHOR_END: column

    /// What each bill has left.
    pub async fn left(
        _ctx: &Ctx,
        keys: Vec<BillId>,
    ) -> Result<std::collections::HashMap<BillId, i64>, ApiError> {
        Ok(keys.into_iter().map(|key| (key, 0)).collect())
    }

    /// An input without its model's fields says it itself.
    #[derive(Debug, zeste::Input)]
    #[input(model = Bill)]
    pub struct SentTo {
        #[input(format = "email")]
        pub sent_to: Option<String>,
    }

    #[test]
    fn the_schemas_say_it() {
        #[derive(Resource)]
        #[resource(model = Bill, path = "bills", out = BillOut, input = BillIn)]
        #[rule(anyone)]
        struct Bills;
        let app = Application::new("Bills", "1").api(Api::new("bills").resource::<Bills>());
        let all = app.openapi()["components"]["schemas"].clone();
        for name in ["BillOut", "BillIn"] {
            let fields = &all[name]["properties"];
            assert_eq!(fields["sent_to"]["format"], "email", "{name}");
            assert_eq!(fields["total"]["format"], "money-cents", "{name}");
            assert_eq!(fields["paid"]["format"], "money-cents", "{name}");
            assert_eq!(fields["copies"]["items"]["format"], "email", "{name}");
        }
        assert_eq!(
            all["BillOut"]["properties"]["left"]["format"],
            "money-cents"
        );
    }

    #[test]
    fn the_input_is_held_to_it() {
        use zeste::api::Input as _;
        let refused = |body: Value| match BillIn::parse(&body, false) {
            Err(ApiError::Validation(errors)) => errors.flat(),
            _ => Vec::new(),
        };
        // Read trimmed, and an empty page allowed by its default.
        let good = json!({
            "sent_to": " jo@example.org ", "total": 1250, "copies": ["a@b.fr"], "page": "",
        });
        assert!(refused(good).is_empty());
        let email = "Enter a valid email address.".to_owned();
        assert_eq!(
            refused(json!({
                "sent_to": "jo", "total": 1, "copies": ["a@b.fr", "jo"], "page": "example.org",
            })),
            [
                ("copies.1".to_owned(), email.clone()),
                ("page".to_owned(), "Enter a valid URL.".to_owned()),
                ("sent_to".to_owned(), email),
            ]
        );
        assert!(SentTo::parse(&json!({"sent_to": "jo"}), true).is_err());
    }
}
