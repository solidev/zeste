//! `#[zeste::json]`: the paths it writes follow serde's attributes (the
//! names serde writes, a default read as Rust reads it, an `Option`, a
//! flattened struct), and their SQL.

use zeste::prelude::*;

#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place {
    pub city: String,
}

#[zeste::json]
#[derive(Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub bill_items: i64,
    #[serde(rename = "six")]
    pub six_months: i64,
    #[serde(default)]
    pub lines: i32,
    #[serde(default = "seven")]
    pub days: i64,
    pub note: Option<String>,
    #[serde(flatten)]
    pub place: Place,
    #[serde(skip)]
    pub cache: i64,
}

fn seven() -> i64 {
    7
}

#[derive(Debug, Clone, Model)]
#[model(table = "t_mapping")]
pub struct Mapping {
    pub id: i64,
    #[column(default = Json::default(), db_default = "'{}'::jsonb")]
    pub stats: Json<Stats>,
}

/// The `WHERE` of a query filtered by `cond`.
fn filter(cond: Cond) -> String {
    let sql = Query::<Mapping>::new()
        .filter(cond)
        .to_sql()
        .unwrap()
        .to_string();
    let (_, filter) = sql.split_once("WHERE ").unwrap();
    filter
        .split_once('\n')
        .map_or(filter, |(f, _)| f)
        .to_owned()
}

#[test]
fn the_keys_are_those_serde_writes() {
    let stats = Mapping::stats();
    assert_eq!(
        filter(stats.bill_items().gt(0)),
        "CAST((\"t0\".\"stats\" ->> 'billItems') AS bigint) > CAST($1 AS bigint)"
    );
    assert_eq!(
        filter(stats.six_months().gt(0)),
        "CAST((\"t0\".\"stats\" ->> 'six') AS bigint) > CAST($1 AS bigint)"
    );
    // Flattened: the inner struct's keys at this level.
    assert_eq!(
        filter(stats.place().city().eq("Rennes")),
        "(\"t0\".\"stats\" ->> 'city') = $1"
    );
}

#[test]
fn a_default_is_read_as_rust_reads_it_and_a_function_s_may_be_missing() {
    let stats = Mapping::stats();
    let _: Typed<i32> = stats.lines();
    assert_eq!(
        filter(stats.lines().eq(2)),
        "COALESCE(CAST((\"t0\".\"stats\" ->> 'lines') AS integer), 0) = CAST($1 AS bigint)"
    );
    let _: Typed<i64, Null> = stats.days();
    let _: Typed<String, Null> = stats.note();
}

#[test]
fn an_ordering_by_a_key_is_its_cast() {
    let sql = Query::<Mapping>::new()
        .order_by([Mapping::stats().bill_items().desc()])
        .to_sql()
        .unwrap()
        .to_string();
    assert!(
        sql.contains("ORDER BY CAST((\"t0\".\"stats\" ->> 'billItems') AS bigint) DESC"),
        "{sql}"
    );
}

#[derive(Debug, zeste::Input)]
#[input(model = Mapping)]
pub struct MappingIn {
    pub stats: Option<Json<Stats>>,
}

/// What an input answers for `body`.
fn answered(body: serde_json::Value) -> serde_json::Value {
    use zeste::api::input::Input as _;
    match MappingIn::parse(&body, false) {
        Ok(_) => serde_json::Value::Null,
        Err(zeste::api::ApiError::Validation(errors)) => serde_json::to_value(errors).unwrap(),
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn an_input_says_where_its_json_is_wrong_in_drf_s_words() {
    use serde_json::json;
    assert_eq!(
        answered(json!({"stats": {"billItems": "a lot", "six": 1, "city": "Rennes"}})),
        json!({"stats": {"billItems": ["A valid integer is required."]}})
    );
    assert_eq!(
        answered(json!({"stats": {"six": 1, "city": "Rennes"}})),
        json!({"stats": {"billItems": ["This field is required."]}})
    );
    assert_eq!(
        answered(json!({"stats": {"billItems": 1, "six": 1, "city": "Rennes"}})),
        serde_json::Value::Null
    );
    // The field's value itself: the field's message.
    assert_eq!(
        answered(json!({"stats": 3})),
        json!({"stats": ["Invalid value."]})
    );
}
