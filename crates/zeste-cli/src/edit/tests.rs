use super::*;

#[test]
fn the_columns_a_models_behaviours_write() {
    let source = "#[zeste::with_fields(zeste::behaviours::tracking)]\n#[derive(Model)]\n\
                  #[model(table = \"t\", behaviours(Tracking, zeste::behaviours::Content))]\n\
                  pub struct Line { pub id: i64 }\n\
                  #[derive(Model)]\npub struct Plain { pub id: i64 }\n";
    assert_eq!(
        behaviour_columns(source, "Line"),
        ["created", "updated", "content_html"]
    );
    assert!(behaviour_columns(source, "Plain").is_empty());
}

#[test]
fn models_and_what_schema_lists() {
    let source = "#[derive(Debug, Clone, Model)]\npub struct Station { pub id: i64 }\n\
                      #[derive(Model)]\npub struct Review { pub id: i64 }\n\
                      #[derive(Debug)]\npub struct NotOne;\n\
                      pub fn schema() -> Vec<zeste::schema::Table> {\n    vec![zeste::schema::Table::of::<Station>()]\n}\n";
    assert_eq!(models(source), ["Station", "Review"]);
    assert_eq!(schema_models(source), Some(vec!["Station".to_owned()]));
    assert_eq!(schema_models("pub fn other() {}"), None);
}

#[test]
fn a_chain_starts_from_a_constructor() {
    let bare =
        "pub fn app() -> zeste::Application {\n    bare_app()\n        .with(Plugin::new())\n}\n";
    assert!(chain_args(bare, "app", "models").is_err());
    let built = "pub fn app() -> zeste::Application {\n    zeste::Application::new(\"x\", \"1\")\n        .models(a_models::migrations())\n}\n";
    assert_eq!(
        chain_args(built, "app", "models").unwrap(),
        ["a_models::migrations()"]
    );
}

const APP: &str = r#"//! The application.

pub fn app() -> zeste::Application {
    zeste::Application::new("Railway", env!("CARGO_PKG_VERSION"))
        .models(network_models::migrations())
        .api(network_api::api())
}
"#;

#[test]
fn a_line_goes_after_the_last_of_its_kind() {
    let out = chain_insert(
        APP,
        "app",
        ".models(fleet_models::migrations())",
        &["models"],
    )
    .unwrap();
    assert_eq!(
            out,
            APP.replace(
                "        .models(network_models::migrations())\n",
                "        .models(network_models::migrations())\n        .models(fleet_models::migrations())\n"
            )
        );
    let out = chain_insert(&out, "app", ".api(fleet_api::api())", &["api", "models"]).unwrap();
    assert!(out.ends_with("        .api(network_api::api())\n        .api(fleet_api::api())\n}\n"));
    // Twice is once.
    assert_eq!(
        chain_insert(&out, "app", ".api(fleet_api::api())", &["api"]).unwrap(),
        out
    );
    assert_eq!(
        chain_args(&out, "app", "models").unwrap(),
        ["network_models::migrations()", "fleet_models::migrations()"]
    );
}

#[test]
fn an_empty_chain_grows_under_its_root() {
    let source = "pub fn api() -> zeste::api::Api {\n    zeste::api::Api::new(\"fleet\")\n}\n";
    let out = chain_insert(
        source,
        "api",
        ".resource::<trains::TrainResource>()",
        &["resource"],
    )
    .unwrap();
    assert_eq!(
        out,
        "pub fn api() -> zeste::api::Api {\n    zeste::api::Api::new(\"fleet\")\n        .resource::<trains::TrainResource>()\n}\n"
    );
}

#[test]
fn a_chain_rewritten_by_hand_is_left_alone() {
    let source =
        "pub fn api() -> zeste::api::Api {\n    zeste::api::Api::new(\"x\").resource::<A>()\n}\n";
    assert!(chain_insert(source, "api", ".resource::<B>()", &["resource"]).is_err());
    assert!(chain_insert("fn other() {}", "api", ".x()", &[]).is_err());
}

#[test]
fn vec_items() {
    let empty = "pub fn schema() -> Vec<Table> {\n    vec![]\n}\n";
    let one = vec_insert(empty, "schema", "Table::of::<A>()").unwrap();
    assert_eq!(
        one,
        "pub fn schema() -> Vec<Table> {\n    vec![\n        Table::of::<A>(),\n    ]\n}\n"
    );
    let two = vec_insert(&one, "schema", "Table::of::<B>()").unwrap();
    assert_eq!(
        two,
        "pub fn schema() -> Vec<Table> {\n    vec![\n        Table::of::<A>(),\n        Table::of::<B>(),\n    ]\n}\n"
    );
    let inline = "fn schema() -> Vec<Table> {\n    vec![Table::of::<A>()]\n}\n";
    assert_eq!(
        vec_insert(inline, "schema", "Table::of::<B>()").unwrap(),
        "fn schema() -> Vec<Table> {\n    vec![Table::of::<A>(), Table::of::<B>()]\n}\n"
    );
    let unterminated =
        "fn schema() -> Vec<Table> {\n    vec![\n        Table::of::<A>()\n    ]\n}\n";
    assert_eq!(
        vec_insert(unterminated, "schema", "Table::of::<B>()").unwrap(),
        "fn schema() -> Vec<Table> {\n    vec![\n        Table::of::<A>(),\n        Table::of::<B>(),\n    ]\n}\n"
    );
}

#[test]
fn modules_and_items() {
    let source = "//! Doc.\n\npub mod a;\n\n/// The api.\npub fn api() {}\n";
    assert_eq!(
        mod_insert(source, "b").unwrap(),
        "//! Doc.\n\npub mod a;\npub mod b;\n\n/// The api.\npub fn api() {}\n"
    );
    let source = "//! Doc.\n\n/// The api.\npub fn api() {}\n";
    assert_eq!(
        mod_insert(source, "b").unwrap(),
        "//! Doc.\n\npub mod b;\n\n/// The api.\npub fn api() {}\n"
    );
    let source = "//! Doc.\n\nuse x::Y;\n\n/// Tables.\npub fn schema() {}\n";
    assert_eq!(
        insert_before_fn(source, "schema", "pub struct A;\n").unwrap(),
        "//! Doc.\n\nuse x::Y;\n\npub struct A;\n\n/// Tables.\npub fn schema() {}\n"
    );
}

#[test]
fn structs_and_imports() {
    let source = "use jiff::{civil::Date, Timestamp as Ts};\nuse zeste::prelude::*;\n#[derive(Debug, Model)]\npub struct T {\n    pub id: i64,\n    pub on: Option<Date>,\n}\n";
    assert_eq!(
        struct_fields(source, "T").unwrap(),
        [
            ("id".to_owned(), "i64".to_owned()),
            ("on".to_owned(), "Option<Date>".to_owned())
        ]
    );
    assert!(has_model(source, "T"));
    assert_eq!(type_roots("Option<jiff::civil::Date>"), ["jiff"]);
    assert_eq!(type_roots("Vec<String>"), Vec::<String>::new());
    assert!(!has_model(source, "U"));
    assert_eq!(
        imports(source),
        [
            ("Date".to_owned(), "jiff::civil::Date".to_owned()),
            ("Ts".to_owned(), "jiff::Timestamp as Ts".to_owned()),
        ]
    );
}

#[test]
fn a_derive_added_to_a_struct() {
    let source = "#[derive(Debug, Clone, Model)]\n#[model(table = \"b\")]\npub struct Book {\n    pub id: i64,\n}\n";
    let added = add_derive(source, "Book", "serde::Serialize").unwrap();
    assert!(
        added.starts_with("#[derive(Debug, Clone, Model, serde::Serialize)]"),
        "{added}"
    );
    assert_eq!(
        add_derive(&added, "Book", "serde::Serialize").unwrap(),
        added
    );
}

#[test]
fn a_models_module_and_its_reexport() {
    let lib = "//! catalog: the models.\n\n/// The tables.\npub fn schema() {}\n";
    let one = module_insert(lib, "book").unwrap();
    assert_eq!(
        one,
        "//! catalog: the models.\n\nmod book;\npub use book::*;\n\n/// The tables.\npub fn schema() {}\n"
    );
    let two = module_insert(&one, "author").unwrap();
    assert!(
        two.contains("mod book;\nmod author;\npub use book::*;\npub use author::*;\n"),
        "{two}"
    );
    // There already: nothing changes.
    assert_eq!(module_insert(&two, "book").unwrap(), two);
    // Neither a module nor a doc: said, to add by hand.
    assert!(module_insert("pub fn schema() {}\n", "book").is_err());
}
