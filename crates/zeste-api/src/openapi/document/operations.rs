//! A resource's operations: the list (its pagination, ordering, search,
//! filters and field selection as parameters, its page as a component),
//! the retrieve, the writes, the deletion and the actions, each with who
//! may call it and what it answers; then the paths, in their trailing
//! slash form, and the reads a cache may keep.
//!
//! [`Document::add`] writes them in that order from a [`ResourceDoc`],
//! what every operation of one resource reads of it: `list.rs` the list,
//! `object.rs` the retrieve, the writes and the deletion, `actions.rs`
//! the actions.

mod actions;
mod list;
mod object;

use serde_json::{Map, Value, json};

use super::{Described, Document};
use crate::openapi::refusals::{allowed, who};
use crate::openapi::text::lower_first;
use crate::openapi::{HIDDEN, Parameter, touched};
use crate::operations::Operations;
use crate::permissions::Actions;

/// One resource's operations being written: the resource described, and
/// what several of its operations share (their titles, the field
/// selection's parameters, the `{id}` segment).
struct ResourceDoc<'a> {
    resource: &'a Described,
    /// Its title inside a sentence: `stations`.
    title: String,
    /// One of its objects: `a station`.
    one: String,
    /// `fields`, `omit` and `include`.
    fields: [Parameter; 3],
    /// The `{id}` segment of an object's path.
    id: Value,
}

impl Document {
    /// Adds a resource's operations, each it answers and someone may
    /// call, and their paths.
    pub(super) fn add(&mut self, resource: Described) {
        self.declare(resource.path, &resource.title, resource.description);
        let doc = ResourceDoc::new(&resource);
        let (mut collection, mut item) = (Map::new(), Map::new());
        if let Some(list) = self.list(&doc) {
            collection.insert("get".to_owned(), list);
        }
        if let Some(retrieve) = self.retrieve(&doc) {
            item.insert("get".to_owned(), retrieve);
        }
        // The writes, each left out when the resource does not answer it.
        if let Some(create) = self.create(&doc) {
            collection.insert("post".to_owned(), create);
        }
        self.updates(&doc, &mut item);
        if let Some(destroy) = self.destroy(&doc) {
            item.insert("delete".to_owned(), destroy);
        }
        let mut paths = vec![
            (format!("/{}", resource.url), collection),
            (format!("/{}/{{id}}", resource.url), item),
        ];
        self.actions(&doc, &mut paths);
        self.insert_paths(&resource, paths);
    }

    /// The paths of a resource, in the document's trailing slash form; its
    /// list, its retrieve and its `cached` actions among the reads a cache
    /// may keep.
    fn insert_paths(&mut self, resource: &Described, paths: Vec<(String, Map<String, Value>)>) {
        let url = &resource.url;
        let cached: Vec<String> = resource
            .actions
            .iter()
            .filter(|a| a.cached)
            .map(|a| match a.detail {
                true => format!("/{url}/{{id}}/{}", a.path),
                false => format!("/{url}/{}", a.path),
            })
            .collect();
        for (path, operations) in paths {
            if operations.is_empty() {
                continue;
            }
            let read = path == format!("/{url}")
                || path == format!("/{url}/{{id}}")
                || cached.contains(&path);
            let path = self.slash.apply(&path);
            if read && operations.contains_key("get") {
                self.kept_reads.push(path.clone());
            }
            self.paths.insert(path, Value::Object(operations));
        }
    }

    /// A read operation in the export formats: the `format` and `export`
    /// parameters, and the media types of its answer.
    fn exported(&self, operation: &mut Value, exports: &[&'static str]) {
        if self.formats.is_empty() {
            return;
        }
        let names: Vec<&str> = self.formats.iter().map(|(n, _)| *n).collect();
        let mut parameters = vec![
            Parameter::new("format", json!({ "type": "string", "enum": names }))
                .described("The answer as a file of this format; or `Accept`."),
        ];
        if !exports.is_empty() {
            parameters.push(
                Parameter::new("export", json!({ "type": "string", "enum": exports }))
                    .described("The export's columns; the first by default."),
            );
        }
        if let Some(list) = operation
            .get_mut("parameters")
            .and_then(Value::as_array_mut)
        {
            list.extend(parameters.iter().map(Parameter::json));
        } else {
            operation["parameters"] =
                Value::Array(parameters.iter().map(Parameter::json).collect());
        }
        if let Some(content) = operation
            .pointer_mut("/responses/200/content")
            .and_then(Value::as_object_mut)
        {
            for (_, media_type) in &self.formats {
                content.insert(
                    (*media_type).to_owned(),
                    json!({ "schema": { "type": "string", "format": "binary" } }),
                );
            }
        }
    }
}

impl<'a> ResourceDoc<'a> {
    fn new(resource: &'a Described) -> ResourceDoc<'a> {
        let fields = [
            Parameter::new("fields", json!({ "type": "string" }))
                .described(&fields_description(resource.aliases)),
            Parameter::new("omit", json!({ "type": "string" })).described(
                "Not these fields, comma-separated; `client_details[code]` keeps the nested \
                 field without `code`.",
            ),
            Parameter::new("include", json!({ "type": "string" })).described(
                "The default fields and these, comma-separated; `client_details[code]` adds \
                 `code` to what the nested field sends, even with `fields`.",
            ),
        ];
        let id = json!({
            "name": "id", "in": "path", "required": true, "schema": resource.key.clone(),
        });
        ResourceDoc {
            resource,
            title: lower_first(&resource.title),
            one: resource.one.clone(),
            fields,
            id,
        }
    }

    /// The operation `action`, with who may call it and whether it needs
    /// credentials: `None` when the resource does not answer it (one of
    /// the six), or when nobody may call it.
    fn operation(&self, action: &str, summary: String) -> Option<Value> {
        let resource = self.resource;
        if Operations::named(action).is_some_and(|op| !resource.operations.has(op)) {
            return None;
        }
        let (names, open) = allowed(&resource.rules, action)?;
        let allowed_text = match open {
            true => "Anyone may call it.".to_owned(),
            false => format!("Who may call it: {}.", names.join(", ")),
        };
        let mut operation = json!({
            "operationId": format!("{}_{action}", resource.ids),
            "summary": summary,
            "tags": [resource.path],
            "x-allowed": names,
        });
        if !open {
            operation["security"] = json!([{ "bearer": [] }]);
        }
        operation["description"] = json!(allowed_text);
        if let Some(hides) = self.hidden(action) {
            operation[HIDDEN] = hides;
        }
        if matches!(action, "create" | "update" | "partial_update" | "destroy") {
            touched::mark(&mut operation, Some(resource.table), resource.touches);
        }
        Some(operation)
    }

    /// The fields each rule's mode hides from the output of `action`, for
    /// the document each user is served: `None` when no mode hides any.
    fn hidden(&self, action: &str) -> Option<Value> {
        if !matches!(
            action,
            "list" | "retrieve" | "create" | "update" | "partial_update"
        ) {
            return None;
        }
        let hides: Vec<Value> = self
            .resource
            .hidden
            .iter()
            .filter(|(_, actions, _)| match actions {
                Actions::All => true,
                Actions::Only(names) => names.contains(&action),
            })
            .map(|(rule, _, fields)| json!([who(rule), fields]))
            .collect();
        hides
            .iter()
            .any(|h| h[1].as_array().is_some_and(|f| !f.is_empty()))
            .then(|| json!(hides))
    }

    /// Sets an operation's parameters: a nested form's parents first.
    fn with(&self, operation: &mut Value, parameters: Vec<Value>) {
        let mut all = self.resource.parents.clone();
        all.extend(parameters);
        operation["parameters"] = Value::Array(all);
    }

    /// The typed parameters an operation reads, after zeste's own.
    fn typed(&self, name: &str) -> Vec<Value> {
        self.resource
            .parameters
            .describe(name)
            .iter()
            .map(Parameter::json)
            .collect()
    }

    /// `fields`, `omit` and `include`.
    fn field_parameters(&self) -> Vec<Value> {
        self.fields.iter().map(Parameter::json).collect()
    }

    /// An object's: its `{id}`, then the field selection.
    fn detail_parameters(&self) -> Vec<Value> {
        let mut parameters = vec![self.id.clone()];
        parameters.extend(self.field_parameters());
        parameters
    }

    /// The resource's input as an operation's body, required.
    fn request(&self, operation: &mut Value) {
        operation["requestBody"] = json!({
            "required": true,
            "content": { "application/json": { "schema": self.resource.body } },
        });
        // An input with files: a form too.
        if let Some(form) = &self.resource.form {
            operation["requestBody"]["content"]["multipart/form-data"] = json!({ "schema": form });
        }
    }
}

/// The description of `fields`: the grammar of a selection, and the names
/// that stand for other fields (`aliases`), when the output has some.
fn fields_description(aliases: &[crate::fields::Alias]) -> String {
    let mut description = "Only these fields, comma-separated (and the mandatory \
         ones). Inside a nested field, the same: `client_details[code,logo_details[url]]`, \
         or `client_details.code`. A nested list that takes filters takes them in \
         parentheses, before its selection: `labels_details(type=bio;ids=1,2)[name]`."
        .to_owned();
    if aliases.is_empty() {
        return description;
    }
    let listed: Vec<String> = aliases
        .iter()
        .map(|alias| {
            let brings: Vec<String> = alias
                .brings
                .iter()
                .map(|name| format!("`{name}`"))
                .collect();
            let name = match alias.prefix {
                true => format!("`{}…`", alias.name),
                false => format!("`{}`", alias.name),
            };
            format!("{name}: {}", brings.join(", "))
        })
        .collect();
    description.push_str(&format!(
        " Names that stand for fields (here and in `omit`, `include`): {}.",
        listed.join("; ")
    ));
    description
}

/// An answer of `status`, its JSON described by `schema`.
fn answer(status: &str, description: &str, schema: Value) -> (String, Value) {
    (
        status.to_owned(),
        json!({
            "description": description,
            // JSON; an `sse` action's events; a file.
            "content": crate::openapi::answers::content(schema),
        }),
    )
}

/// Says what an operation does, before who may call it.
fn explain(operation: &mut Value, text: &str) {
    let after = operation["description"].as_str().unwrap_or_default();
    operation["description"] = json!(match after.is_empty() {
        true => text.to_owned(),
        false => format!("{text}\n\n{after}"),
    });
}

/// Sets an operation's answers: the one it gives, then its refusals.
fn responses(operation: &mut Value, ok: (String, Value), refused: Map<String, Value>) {
    let mut all = Map::from_iter([ok]);
    all.extend(refused);
    operation["responses"] = Value::Object(all);
}
