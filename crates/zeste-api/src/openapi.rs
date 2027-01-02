//! The OpenAPI description of the resources.
//!
//! Nothing is written twice: each derive already knows what it serves, and
//! says it. A serializer gives the schema of its output, an input the
//! schema of its body, a filterset its parameters, a resource its routes
//! and who may call them. [`Document`] puts them together:
//!
//! ```ignore
//! # // from: examples/api/tests/api.rs#document
//! let document = Document::new("The stations", "1.0")
//!     .resource::<StationResource>()
//!     .resource::<WagonResource>()
//!     .build();
//! ```
//!
//! The result is an OpenAPI 3.1 document as JSON; serving it is one route
//! of the application.
//!
//! [`Components`] (the schemas named once) and [`Parameter`] are here; the
//! rest by concern: `components.rs` (naming a schema, taking it back),
//! `schema.rs` ([`JsonSchema`], [`ObjectSchema`], [`JsonKey`], [`AnyJson`]),
//! `values.rs` and `containers.rs` (their implementations for the usual
//! types), `text.rs` (summaries and titles from the code's names and
//! comments), `refusals.rs` (who may call, the answers of a refusal),
//! `document.rs` ([`Document`], the document being written, and its parts),
//! `documents.rs` ([`Documents`], the document cut by domain and by user),
//! `derive.rs` (what `#[derive(JsonSchema)]` writes with).

use std::collections::BTreeMap;

mod answers;
mod components;
mod containers;
mod declared;
#[doc(hidden)]
pub mod derive;
mod document;
pub(crate) mod documents;
mod forms;
pub mod limits;
mod refusals;
mod schema;
#[cfg(test)]
mod tests;
mod text;
mod touched;
mod values;
mod whose;

pub use components::short_name;
pub use containers::nullable;
pub use document::Document;
pub(crate) use document::Group;
pub use limits::{Format, Limits, Mistakes};
pub use schema::{AnyJson, JsonKey, JsonSchema, ObjectSchema};
pub use text::{humane, title_or};

pub use documents::Documents;
pub use touched::TOUCHES;
pub use whose::RESOURCE;
pub(crate) use whose::Served;
#[doc(hidden)]
pub use whose::{listed, mark};

use serde_json::{Value, json};

/// The schemas a document names once and refers to (`#/components/schemas`).
#[derive(Debug, Default, Clone)]
pub struct Components {
    schemas: BTreeMap<String, Value>,
    /// The type each name was given to, when it was named by its type
    /// ([`Components::named_type`]): two types of the same name in two
    /// modules are not one schema.
    types: BTreeMap<String, &'static str>,
    /// Who may read the fields marked [`READABLE`], by their mark.
    readable: Vec<crate::fields::Readable>,
    /// What was added, in order: what [`Components::undo`] takes back.
    added: Vec<Added>,
}

/// A change to the [`Components`], to take back.
#[derive(Debug, Clone)]
enum Added {
    /// A schema of a new name.
    Schema(String),
    /// A name given to a type, and the type it was given to before.
    Type(String, Option<&'static str>),
}

/// Where the [`Components`] were ([`Components::mark`]).
pub(crate) struct Mark {
    added: usize,
    readable: usize,
}

/// The mark of a property only some users may read (`readable(..)`): the
/// index of its rule. Taken out of every document written.
#[doc(hidden)]
pub const READABLE: &str = "x-zeste-readable";

/// The mark of an operation whose modes hide fields: who each rule lets
/// in, with the fields its mode hides. Taken out of every document written.
pub(crate) const HIDDEN: &str = "x-zeste-hidden";

/// A parameter of the query string, or a segment of the path.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    /// Its name.
    pub name: String,
    /// Must it be given?
    pub required: bool,
    /// The JSON schema of its value.
    pub schema: Value,
    /// What it does, for the document's readers.
    pub description: Option<String>,
    /// A segment of the path (`{line}`), not of the query string.
    pub in_path: bool,
    /// Said `deprecated` in the document: a parameter the resource
    /// refuses (`#[filterset(refuse(..))]`).
    pub deprecated: bool,
}

impl Parameter {
    /// A parameter of the query string, optional, without a description.
    pub fn new(name: &str, schema: Value) -> Parameter {
        Parameter {
            name: name.to_owned(),
            required: false,
            schema,
            description: None,
            in_path: false,
            deprecated: false,
        }
    }

    /// A segment of the path, `{name}`: always required.
    pub fn path(name: &str, schema: Value) -> Parameter {
        Parameter {
            in_path: true,
            required: true,
            ..Parameter::new(name, schema)
        }
    }

    /// Whether it must be given.
    pub fn required(mut self, required: bool) -> Parameter {
        self.required = required;
        self
    }

    /// What it does, for the document's readers.
    pub fn described(mut self, description: &str) -> Parameter {
        self.description = Some(description.to_owned());
        self
    }

    /// Said `deprecated` in the document.
    pub fn deprecated(mut self) -> Parameter {
        self.deprecated = true;
        self
    }

    fn json(&self) -> Value {
        let place = match self.in_path {
            true => "path",
            false => "query",
        };
        let mut out = json!({
            "name": self.name, "in": place, "required": self.required, "schema": self.schema,
        });
        if let Some(description) = &self.description {
            out["description"] = json!(description);
        }
        if self.deprecated {
            out["deprecated"] = json!(true);
        }
        out
    }
}
