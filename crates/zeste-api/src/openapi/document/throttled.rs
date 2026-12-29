//! The `429` (with `Retry-After`) in the answers of the operations a
//! throttle counts: those of a resource or a view that say their rates,
//! or that leave them to an application that throttles; never one that
//! says `throttle(none)`. Added once the operations are written, by
//! their ids. An action that says its own `429` (`answers(429 = T)`)
//! keeps it.

use serde_json::Value;

use super::Document;
use crate::openapi::refusals::refusals;
use crate::resource::Writes;

impl Document {
    /// A `429` (with `Retry-After`) in the answers of the operations of
    /// `path` that the throttle counts: `host` is their host's
    /// throttling, `operations` their names and their own.
    pub(super) fn throttled(
        &mut self,
        path: &str,
        host: Option<crate::throttle::Declared>,
        operations: &[(&'static str, Option<crate::throttle::Declared>)],
    ) {
        use crate::throttle::Declared;
        let ids: Vec<String> = operations
            .iter()
            .filter(|(_, own)| match own.or(host) {
                None => self.throttles,
                Some(Declared::None) => false,
                Some(Declared::Rates { .. }) => true,
            })
            .flat_map(|(name, _)| [format!("{path}_{name}"), format!("{path}_{name}_object")])
            .collect();
        if ids.is_empty() {
            return;
        }
        let answer = refusals(&mut self.components, &["429"]).remove("429");
        for item in self.paths.values_mut() {
            let Some(item) = item.as_object_mut() else {
                continue;
            };
            for operation in item.values_mut() {
                let id = operation.get("operationId").and_then(Value::as_str);
                if id.is_some_and(|id| ids.iter().any(|i| i == id))
                    && let (Some(answer), Some(responses)) = (
                        answer.clone(),
                        operation
                            .get_mut("responses")
                            .and_then(Value::as_object_mut),
                    )
                {
                    // An action's own `429 = Type` stays.
                    responses.entry("429").or_insert(answer);
                }
            }
        }
    }

    /// A `429` in the answers of `R`'s throttled operations, whose ids
    /// start with `ids`.
    pub(super) fn throttled_resource<R: Writes>(&mut self, ids: &str) {
        let mut operations: Vec<(&'static str, Option<crate::throttle::Declared>)> = [
            "list",
            "retrieve",
            "create",
            "update",
            "partial_update",
            "destroy",
        ]
        .map(|name| (name, None))
        .to_vec();
        operations.extend(R::actions().iter().map(|a| (a.name, a.throttle)));
        self.throttled(ids, R::THROTTLE, &operations);
    }
}
