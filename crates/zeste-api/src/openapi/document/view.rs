//! A view's routes in the document: its actions under its tag, each an
//! operation of its own, with who may call it and the refusals it may
//! answer.

use serde_json::{Map, Value, json};

use super::{DescribedAction, Document};
use crate::openapi::refusals::{allowed, refusals};
use crate::openapi::text::summarized;
use crate::openapi::{Parameter, humane, title_or};
use crate::permissions::{Actions, Who};
use crate::resource::Method;

impl Document {
    /// Adds the routes of a view: its actions, under its tag.
    pub fn view<V: crate::view::View>(mut self) -> Document {
        let rules: Vec<(Who, Actions)> = V::rules()
            .iter()
            .map(|rule| (rule.who, rule.actions))
            .collect();
        let actions: Vec<DescribedAction> = V::actions()
            .iter()
            .map(|a| self.described_action(a))
            .collect();
        let mut parameters = crate::parameters::ParameterSet::default();
        V::parameters(&mut parameters);
        let kind = match V::ENDPOINT {
            true => crate::serve::Kind::Endpoint,
            false => crate::serve::Kind::View,
        };
        let title = title_or(V::TITLE, V::PATH);
        self.add_view(
            V::PATH,
            &title,
            V::DESCRIPTION,
            kind,
            &rules,
            &actions,
            &parameters,
        );
        let operations: Vec<(&'static str, Option<crate::throttle::Declared>)> =
            V::actions().iter().map(|a| (a.name, a.throttle)).collect();
        self.throttled(V::PATH, V::THROTTLE, &operations);
        self
    }

    /// The operations of a view's actions.
    #[allow(clippy::too_many_arguments)]
    fn add_view(
        &mut self,
        view_path: &'static str,
        title: &str,
        description: &'static str,
        kind: crate::serve::Kind,
        rules: &[(Who, Actions)],
        actions: &[DescribedAction],
        parameters: &crate::parameters::ParameterSet,
    ) {
        self.declare(view_path, title, description);
        for action in actions {
            let Some(operation) = self.view_action(view_path, rules, action, parameters) else {
                continue;
            };
            let route = crate::serve::ActionRoute {
                name: action.name,
                detail: false,
                method: action.method,
                path: action.path,
                cached: action.cached,
                reads: &[],
                status: action.status,
                throttle: None,
                transfer: crate::Transfer::default(),
            };
            let path = self.slash.apply(&route.url(kind, view_path));
            if action.cached && action.method == Method::Get && !self.kept_reads.contains(&path) {
                self.kept_reads.push(path.clone());
            }
            let entry = self
                .paths
                .entry(path)
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(operations) = entry {
                operations.insert(action.method.lower().to_owned(), operation);
            }
        }
    }

    /// The operation of a view's action, `None` when nobody may call it.
    fn view_action(
        &mut self,
        view_path: &'static str,
        rules: &[(Who, Actions)],
        action: &DescribedAction,
        parameters: &crate::parameters::ParameterSet,
    ) -> Option<Value> {
        let (names, open) = allowed(rules, action.name)?;
        let (summary, rest) = summarized(action.description);
        let summary = summary.unwrap_or_else(|| humane(action.name));
        let mut operation = json!({
            "operationId": operation_id(view_path, action.name),
            "summary": summary,
            "tags": [view_path],
            "x-allowed": names,
        });
        crate::openapi::touched::mark(&mut operation, None, action.touches);
        if !open {
            operation["security"] = json!([{ "bearer": [] }]);
        }
        let allowed_text = match open {
            true => "Anyone may call it.".to_owned(),
            false => format!("Who may call it: {}.", names.join(", ")),
        };
        operation["description"] = json!(match rest.is_empty() {
            true => allowed_text,
            false => format!("{rest}\n\n{allowed_text}"),
        });
        let mut listed: Vec<Value> = action.path_parameters.iter().map(Parameter::json).collect();
        listed.extend(action.parameters.iter().map(Parameter::json));
        listed.extend(parameters.describe(action.name).iter().map(Parameter::json));
        operation["parameters"] = Value::Array(once_each(listed));
        if let Some((schema, required)) = &action.body {
            operation["requestBody"] = json!({
                "required": required,
                "content": { "application/json": { "schema": schema } },
            });
        }
        if let Some(parts) = action.uploads {
            operation["requestBody"] = crate::openapi::forms::uploads_body(parts);
        }
        // A 404 from the action itself (`ApiError::NotFound`: what it
        // looks for is not there), or a segment that does not parse.
        let codes = vec!["400", "401", "403", "404"];
        let mut responses = Map::from_iter([(
            action.status.to_string(),
            json!({
                "description": "The action's answer.",
                "content": crate::openapi::answers::content(action.answer.clone()),
            }),
        )]);
        responses.extend(crate::openapi::answers::of_a_file(
            &action.answer,
            action.method,
        ));
        responses.extend(refusals(&mut self.components, &codes));
        responses.extend(self.declared(action));
        operation["responses"] = Value::Object(responses);
        Some(operation)
    }
}

/// A view's action's operation id: its path, its slashes `_`, then the
/// action's name unless the path ends with it (an endpoint's, whose path
/// is its function's: `signals/departed` is `signals_departed`).
fn operation_id(view_path: &str, action: &str) -> String {
    let base = view_path.replace('/', "_");
    match base == action || base.ends_with(&format!("_{action}")) {
        true => base,
        false => format!("{base}_{action}"),
    }
}

/// Each parameter once (by its name and place): a typed parameter the
/// view declares and an action reads by `#[parameters]` is one.
pub(super) fn once_each(listed: Vec<Value>) -> Vec<Value> {
    let mut seen = std::collections::HashSet::new();
    listed
        .into_iter()
        .filter(|p| seen.insert((p["name"].to_string(), p["in"].to_string())))
        .collect()
}
