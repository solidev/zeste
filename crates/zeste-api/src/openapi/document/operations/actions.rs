//! A resource's actions: each an operation at its own path, under the
//! list's or an object's, its summary and description from its doc
//! comment, its parameters, its body and its answer as the `#[actions]`
//! macro described them.

use serde_json::{Map, Value, json};

use super::{Document, ResourceDoc, answer, explain, responses};
use crate::openapi::document::DescribedAction;
use crate::openapi::refusals::refusals;
use crate::openapi::text::summarized;
use crate::openapi::{Parameter, humane, touched};

impl Document {
    /// Adds each action someone may call to `paths`: at a path of its own,
    /// or beside another action of the same path, by its method.
    pub(super) fn actions(
        &mut self,
        doc: &ResourceDoc,
        paths: &mut Vec<(String, Map<String, Value>)>,
    ) {
        let url = &doc.resource.url;
        for action in &doc.resource.actions {
            let Some(operation) = self.action(doc, action) else {
                continue;
            };
            let path = match action.detail {
                true => format!("/{url}/{{id}}/{}", action.path),
                false => format!("/{url}/{}", action.path),
            };
            let method = action.method.lower().to_owned();
            // Two actions of one path, by their methods.
            match paths.iter_mut().find(|(at, _)| *at == path) {
                Some((_, operations)) => {
                    operations.insert(method, operation);
                }
                None => paths.push((path, Map::from_iter([(method, operation)]))),
            }
        }
    }

    /// The operation of an action, `None` when nobody may call it.
    fn action(&mut self, doc: &ResourceDoc, action: &DescribedAction) -> Option<Value> {
        let resource = doc.resource;
        // Its comment's first sentence is its summary, the rest its
        // description.
        let (summary, rest) = summarized(action.description);
        let summary = summary.unwrap_or_else(|| humane(action.name));
        let mut operation = doc.operation(action.name, summary)?;
        touched::mark(&mut operation, Some(resource.table), action.touches);
        // An object action named as a list action: an id of its own
        // (the list's keeps `<path>_<name>`).
        if action.detail
            && resource
                .actions
                .iter()
                .any(|a| !a.detail && a.name == action.name)
        {
            operation["operationId"] = json!(format!("{}_{}_object", resource.ids, action.name));
        }
        if !rest.is_empty() {
            explain(&mut operation, &rest);
        }
        let mut parameters = Vec::new();
        if action.detail {
            parameters.push(doc.id.clone());
        }
        parameters.extend(action.path_parameters.iter().map(Parameter::json));
        parameters.extend(action.parameters.iter().map(Parameter::json));
        parameters.extend(doc.typed(action.name));
        doc.with(&mut operation, super::super::view::once_each(parameters));
        if let Some((schema, required)) = &action.body {
            operation["requestBody"] = json!({
                "required": required,
                "content": { "application/json": { "schema": schema } },
            });
        }
        if let Some(parts) = action.uploads {
            operation["requestBody"] = crate::openapi::forms::uploads_body(parts);
        }
        // The object, a segment, or what the action looks for.
        let codes = vec!["400", "401", "403", "404"];
        let mut refused = crate::openapi::answers::of_a_file(&action.answer, action.method);
        refused.extend(refusals(&mut self.components, &codes));
        refused.extend(self.declared(action));
        responses(
            &mut operation,
            answer(
                &action.status.to_string(),
                "The action's answer.",
                action.answer.clone(),
            ),
            refused,
        );
        Some(operation)
    }
}
