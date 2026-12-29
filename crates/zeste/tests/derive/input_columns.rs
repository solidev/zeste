//! `#[zeste::input]`: fields generated from the model's columns, with what
//! the model says of them (type, `max_length`, blank, key, defaults,
//! unique sets, docs); what the derive then makes of them, as it does of
//! fields written by hand.

use serde_json::{Value, json};
use zeste::Input;
use zeste::api::ApiError;

/// The models, in a module of their own, as a crate's `models.rs`.
pub mod models {
    use zeste::db::types::Bytes;
    use zeste::prelude::*;

    #[derive(Debug, Clone, Model)]
    #[model(table = "inc_line")]
    pub struct Line {
        pub id: LineId,
        #[column(max_length = 50)]
        pub name: String,
    }

    #[derive(Debug, Clone, Model)]
    #[model(table = "inc_stop")]
    #[allow(dead_code)] // `upper_code`: read by the derive's code only
    #[unique(on(line_id, rank))]
    pub struct Stop {
        pub id: StopId,
        /// The stop's code, as the timetables print it.
        #[column(max_length = 8, unique)]
        pub code: String,
        #[column(max_length = 50)]
        pub name: String,
        #[column(max_length = 200, db_default = "''")]
        pub note: String,
        pub city: Option<String>,
        #[column(default = 1)]
        pub rank: i32,
        #[column(db_default = "true")]
        pub open: bool,
        #[fk(Line)]
        pub line_id: LineId,
        #[column(generated = "upper(code)")]
        pub upper_code: String,
    }

    /// A ticket and its signature: a binary column.
    #[derive(Debug, Clone, Model)]
    #[model(table = "inc_ticket")]
    pub struct Ticket {
        pub id: TicketId,
        #[column(max_length = 20)]
        pub code: String,
        pub signature: Bytes,
    }
}

use models::{LineId, Stop, Ticket};

/// Every column it may write; the rank checked, the city not blank.
#[zeste::input(model = Stop, fields = all)]
pub struct StopIn {
    #[input(min = 1)]
    pub rank: _,
    #[input(allow_blank = false)]
    pub city: _,
    /// Read for a hook: no column.
    #[input(skip, optional)]
    pub reason: Option<String>,
}

/// Some columns, keys under their columns' names.
#[zeste::input(model = Stop, fields(name, line_id), keys = columns)]
pub struct StopMoveIn;

fn errors(body: Value) -> Value {
    match StopIn::parse(&body, false) {
        Err(ApiError::Validation(errors)) => json!(errors),
        other => panic!("expected validation errors, got {other:?}"),
    }
}

#[test]
fn the_fields_and_what_they_write() {
    let names: Vec<_> = StopIn::COLUMNS.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        ["rank", "city", "code", "name", "note", "open", "line"],
        "the fields written first, as DRF's declared ones; not the key, the generated \
         column, a skipped field"
    );
    assert!(StopIn::COLUMNS.contains(&("line", "line_id")));
    let generated: Vec<_> = StopIn::GENERATED
        .iter()
        .map(|(column, _)| *column)
        .collect();
    assert_eq!(generated, ["code", "name", "note", "open", "line_id"]);
    assert_eq!(
        StopMoveIn::COLUMNS,
        &[("name", "name"), ("line_id", "line_id")]
    );
}

#[test]
fn what_is_required_and_checked() {
    let found = errors(json!({ "code": "far too long", "city": "", "rank": 0 }));
    assert_eq!(
        found["code"],
        json!(["Ensure this field has no more than 8 characters."])
    );
    assert_eq!(found["name"], json!(["This field is required."]));
    assert_eq!(found["line"], json!(["This field is required."]));
    assert_eq!(found["city"], json!(["This field may not be blank."]));
    assert!(found["rank"].is_array(), "{found}");
    for optional in ["note", "open", "reason"] {
        assert!(found.get(optional).is_none(), "{optional}: {found}");
    }
}

#[test]
fn the_defaults() {
    let body = json!({ "code": "A1", "name": "Gare", "note": "", "line": 3 });
    let stop = StopIn::parse(&body, false).unwrap();
    assert_eq!(
        stop.note.as_deref(),
        Some(""),
        "a blank text whose default is empty"
    );
    let _: Option<LineId> = stop.line_id;
    assert!(stop.reason.is_none());
    let sql = stop.insert().to_sql().unwrap();
    let (columns, _) = sql.text.split_once("VALUES").unwrap();
    assert!(
        columns.contains("\"rank\""),
        "the model's Rust default: {sql}"
    );
    assert!(
        !columns.contains("\"open\""),
        "the database's default: {sql}"
    );
}

#[test]
fn the_unique_sets() {
    let sets: Vec<Vec<_>> = StopIn::unique_sets()
        .into_iter()
        .map(|set| set.fields)
        .collect();
    assert_eq!(
        sets,
        [
            vec![("code", "code")],
            vec![("line", "line_id"), ("rank", "rank")]
        ]
    );
    assert!(
        StopMoveIn::unique_sets().is_empty(),
        "partly outside the input"
    );
}

#[test]
fn the_document_reads_the_models_docs() {
    let mut components = zeste::api::openapi::Components::default();
    let reference = StopIn::schema(&mut components);
    let schema = components.resolve(&reference).unwrap_or(reference.clone());
    let code = &schema["properties"]["code"];
    assert_eq!(
        code["description"],
        "The stop's code, as the timetables print it."
    );
    assert_eq!(code["maxLength"], 8);
}

/// Every column but the binary one: Django's `BinaryField` is not
/// editable.
#[zeste::input(model = Ticket, fields = all)]
pub struct TicketIn;

/// The binary column, named: in base64.
#[zeste::input(model = Ticket, fields(code, signature))]
pub struct TicketSignedIn;

/// A serializer from the model keeps it, as DRF sends it.
#[zeste::serializer(model = Ticket, fields = all)]
pub struct TicketOut;

#[test]
fn a_binary_column_only_when_named() {
    assert_eq!(TicketIn::COLUMNS, &[("code", "code")]);
    assert_eq!(
        TicketSignedIn::COLUMNS,
        &[("code", "code"), ("signature", "signature")]
    );
    let signed =
        TicketSignedIn::parse(&json!({"code": "T1", "signature": "AAH/"}), false).expect("valid");
    let sql = format!("{:?}", signed.insert().to_sql().unwrap().params);
    assert!(sql.contains("Binary([0, 1, 255])"), "{sql}");
    let mut components = zeste::api::openapi::Components::default();
    let reference = <TicketOut as zeste::api::openapi::JsonSchema>::schema(&mut components);
    let schema = components.resolve(&reference).unwrap_or(reference.clone());
    assert_eq!(schema["properties"]["signature"]["format"], "byte");
}
