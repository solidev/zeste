//! What zeste asks of a type held in a JSON column: its OpenAPI schema
//! ([`JsonSchema`]), its node in a query ([`JsonPaths`]).

use serde_json::{Map, Value, json};
use zeste_core::api::openapi::{Components, JsonSchema};
use zeste_query::i18n::Language;
use zeste_query::path::Nullity;
use zeste_query::{JsonAt, JsonPaths};

use crate::cell::{Cell, is_one};
use crate::check::MOST_HEAD;
use crate::table::Table;

/// The node says whether there is one, and compares it whole: what a table
/// holds is for its readers, not for a query.
impl<L: Language> JsonPaths for Table<L> {
    type At<N: Nullity> = JsonAt<Self, N>;
    fn node<N: Nullity>(at: JsonAt<Self, N>) -> JsonAt<Self, N> {
        at
    }
}

/// `Table`, or `Table_Lang` with several languages.
fn named<L: Language>(what: &str) -> String {
    let lang = std::any::type_name::<L>();
    match is_one::<L>() {
        true => what.to_owned(),
        false => format!("{what}_{}", lang.rsplit("::").next().unwrap_or(lang)),
    }
}

impl<L: Language> JsonSchema for Table<L> {
    fn schema(components: &mut Components) -> Value {
        components.named_type::<Self>(&Self::schema_name(), |components| {
            let cell = Cell::<L>::schema(components);
            json!({
                "type": "object",
                "description": "A table: a full grid of cells, its first rows the header, some cells merged.",
                "required": ["rows"],
                "additionalProperties": false,
                "properties": {
                    "head": {
                        "type": "integer", "minimum": 0, "maximum": MOST_HEAD, "default": 0,
                        "description": "How many of the first rows are the header.",
                    },
                    "columns": {
                        "type": "array", "items": column(),
                        "description": "What is said of each column: all of them, or none.",
                    },
                    "rows": {
                        "type": "array", "items": { "type": "array", "items": cell },
                        "description": "Every row, each with as many cells; one hidden by a merge is there, empty.",
                    },
                    "merges": {
                        "type": "array", "items": merge(),
                        "description": "The cells shown as one.",
                    },
                },
            })
        })
    }

    fn schema_name() -> String {
        named::<L>("Table")
    }
}

impl<L: Language> JsonSchema for Cell<L> {
    fn schema(components: &mut Components) -> Value {
        if is_one::<L>() {
            return json!({ "type": "string" });
        }
        components.named_type::<Self>(&Self::schema_name(), |_| {
            let text = |code: &&str| ((*code).to_owned(), json!({ "type": "string" }));
            let texts: Map<String, Value> = L::CODES.iter().map(text).collect();
            json!({
                "description": "A text for every language, or a text per language: one that is absent is to be translated.",
                "anyOf": [
                    { "type": "string" },
                    { "type": "object", "additionalProperties": false, "properties": texts },
                ],
            })
        })
    }

    fn schema_name() -> String {
        named::<L>("Cell")
    }
}

fn column() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "align": { "type": "string", "enum": ["left", "center", "right"] },
            "width": {
                "type": "integer", "minimum": 1, "maximum": 100,
                "description": "In hundredths of the table's.",
            },
        },
    })
}

fn merge() -> Value {
    let from = json!({ "type": "integer", "minimum": 0 });
    let count = json!({ "type": "integer", "minimum": 1 });
    json!({
        "type": "object",
        "description": "Its first cell, from 0, and how many rows and columns it covers.",
        "required": ["row", "col", "rows", "cols"],
        "additionalProperties": false,
        "properties": { "row": from, "col": from, "rows": count, "cols": count },
    })
}
