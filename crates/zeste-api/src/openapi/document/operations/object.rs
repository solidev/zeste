//! A resource's operations on one object, and its creation: the retrieve,
//! the creation, the replacement and the change (each with the field
//! selection: they answer the object), the deletion (its answer, empty or
//! what it did; its refusal while rows point to the object).

use serde_json::{Map, Value, json};

use super::{Document, ResourceDoc, answer, explain, responses};
use crate::openapi::declared::declared;
use crate::openapi::refusals::refusals;

impl Document {
    /// The retrieve, `None` when the resource does not answer it or
    /// nobody may call it.
    pub(super) fn retrieve(&mut self, doc: &ResourceDoc) -> Option<Value> {
        let mut retrieve = doc.operation("retrieve", format!("Retrieve {}", doc.one))?;
        doc.with(
            &mut retrieve,
            [doc.detail_parameters(), doc.typed("retrieve")].concat(),
        );
        responses(
            &mut retrieve,
            answer("200", "The object.", doc.resource.out.clone()),
            refusals(&mut self.components, &["400", "401", "403", "404"]),
        );
        explain(&mut retrieve, "One object, by its key.");
        self.exported(&mut retrieve, &doc.resource.exports);
        Some(retrieve)
    }

    /// A write's refusals: zeste's, by their `codes`, and the resource's
    /// own (`answers(..)`). A status of both has either body.
    fn write_refusals(&mut self, doc: &ResourceDoc, codes: &[&str]) -> Map<String, Value> {
        let mut all = refusals(&mut self.components, codes);
        for (code, own) in declared(&mut self.components, &doc.resource.answers) {
            let merged = match all.remove(&code) {
                Some(zestes) => either(&zestes, &own),
                None => own,
            };
            all.insert(code, merged);
        }
        all
    }

    /// The creation.
    pub(super) fn create(&mut self, doc: &ResourceDoc) -> Option<Value> {
        let mut create = doc.operation("create", format!("Create {}", doc.one))?;
        doc.with(
            &mut create,
            [doc.field_parameters(), doc.typed("create")].concat(),
        );
        doc.request(&mut create);
        responses(
            &mut create,
            answer("201", "The object created.", doc.resource.out.clone()),
            self.write_refusals(doc, &["400", "401", "403"]),
        );
        explain(
            &mut create,
            "Creates an object from the body, and answers it as it is then read.",
        );
        Some(create)
    }

    /// The replacement (`PUT`) and the change (`PATCH`), into the object's
    /// path: each the resource answers and someone may call.
    pub(super) fn updates(&mut self, doc: &ResourceDoc, item: &mut Map<String, Value>) {
        for (action, method, summary, text) in [
            (
                "update",
                "put",
                "Replace",
                "Replaces the object's fields with the body's, sent whole as for a \
                 creation, and answers the object afterwards.",
            ),
            (
                "partial_update",
                "patch",
                "Change",
                "Changes the fields the body sends, and answers the object afterwards.",
            ),
        ] {
            let summary = format!("{summary} {}", doc.one);
            if let Some(mut update) = doc.operation(action, summary) {
                doc.with(
                    &mut update,
                    [doc.detail_parameters(), doc.typed(action)].concat(),
                );
                doc.request(&mut update);
                responses(
                    &mut update,
                    answer("200", "The object afterwards.", doc.resource.out.clone()),
                    self.write_refusals(doc, &["400", "401", "403", "404"]),
                );
                explain(&mut update, text);
                item.insert(method.to_owned(), update);
            }
        }
    }

    /// The deletion: what it did, or an empty answer; a 409 while rows
    /// that are not deleted with it point to the object.
    pub(super) fn destroy(&mut self, doc: &ResourceDoc) -> Option<Value> {
        let mut destroy = doc.operation("destroy", format!("Delete {}", doc.one))?;
        doc.with(
            &mut destroy,
            [vec![doc.id.clone()], doc.typed("destroy")].concat(),
        );
        let mut all = match &doc.resource.deletion {
            Some(schema) => {
                explain(
                    &mut destroy,
                    "Deletes the object, and answers what the deletion did. Refused (409) \
                     while rows that are not deleted with it point to it.",
                );
                Map::from_iter([answer("200", "What the deletion did.", schema.clone())])
            }
            None => {
                explain(
                    &mut destroy,
                    "Deletes the object; the answer is empty. Refused (409) while rows \
                     that are not deleted with it point to it.",
                );
                Map::from_iter([(
                    "204".to_owned(),
                    json!({ "description": "Deleted: an empty answer." }),
                )])
            }
        };
        all.extend(self.write_refusals(doc, &["400", "401", "403", "404", "409"]));
        destroy["responses"] = Value::Object(all);
        Some(destroy)
    }
}

/// Two answers of one status as one: each says why, the body is of either
/// schema.
fn either(a: &Value, b: &Value) -> Value {
    let said = |answer: &Value| answer["description"].as_str().unwrap_or("").to_owned();
    let schema = |answer: &Value| answer["content"]["application/json"]["schema"].clone();
    json!({
        "description": format!("{} Or: {}", said(a), said(b)),
        "content": { "application/json": { "schema": { "anyOf": [schema(a), schema(b)] } } },
    })
}
