//! What a write changes besides its own resource (`touches(Invoice)`,
//! `x-touches`): an operation carries its tables in a mark, which the
//! document written makes the paths of their resources, and which the
//! tests' client compares with the tables the operation wrote.

use serde_json::{Map, Value, json};

use super::documents::{Documents, METHODS};
use super::whose::{Named, Served};

/// The extension: the paths of the other resources an operation writes.
pub const TOUCHES: &str = "x-touches";

/// zeste's mark: its own table, and those its `touches(..)` names.
const MARK: &str = "x-zeste-touches";

/// The mark of an operation that says what it touches, be it nothing; its
/// own table, when it is a resource's.
pub(crate) fn mark(operation: &mut Value, own: Option<&str>, touches: Option<&[&str]>) {
    if let Some(tables) = touches {
        operation[MARK] = json!({ "own": own, "tables": tables });
    }
}

/// The tables a mark names.
fn tables(mark: &Value) -> impl Iterator<Item = &str> {
    let all = mark["tables"].as_array().into_iter().flatten();
    all.filter_map(Value::as_str)
}

/// The mark of an operation made the paths of the resources it touches;
/// those its reader cannot open are left out.
pub(crate) fn name(operation: &mut Map<String, Value>, named: &Named) {
    let Some(mark) = operation.remove(MARK) else {
        return;
    };
    let mut paths: Vec<&str> = tables(&mark)
        .filter_map(|table| named.get(&zeste_query::table_hash(table)))
        .map(String::as_str)
        .collect();
    paths.sort_unstable();
    paths.dedup();
    if !paths.is_empty() {
        operation.insert(TOUCHES.to_owned(), json!(paths));
    }
}

/// What `zeste check` refuses: a `touches(..)` that names a model no
/// resource serves.
pub(crate) fn problems(document: &Value, served: &[Served]) -> Vec<String> {
    let mut out = Vec::new();
    for (path, item) in document["paths"].as_object().into_iter().flatten() {
        for (method, operation) in item.as_object().into_iter().flatten() {
            for table in tables(&operation[MARK]) {
                if !served.iter().any(|one| one.table == table) {
                    out.push(format!(
                        "{} {path}: its `touches(..)` names the model of `{table}`, which no \
                         resource serves: no screen shows it",
                        method.to_ascii_uppercase()
                    ));
                }
            }
        }
    }
    out
}

impl Documents {
    /// The tables `wrote` that an operation (`POST` of
    /// `/orders/{id}/bill`) does not say it touches, among those a resource
    /// serves, each told: for the tests' client. An operation without
    /// `touches(..)` says nothing, and is not asked.
    #[doc(hidden)]
    pub fn untold(&self, path: &str, method: &str, wrote: &[&str]) -> Vec<String> {
        let method = method.to_ascii_lowercase();
        if !METHODS.contains(&method.as_str()) {
            return Vec::new();
        }
        let mark = &self.raw()["paths"][path][&method][MARK];
        if mark.is_null() {
            return Vec::new();
        }
        let told = |table: &str| mark["own"] == table || tables(mark).any(|t| t == table);
        let served = self.served();
        (wrote.iter().filter(|table| !told(table)))
            .filter_map(|table| {
                let one = served.iter().find(|one| one.table == *table)?;
                Some(format!(
                    "it wrote the table `{table}`, which `{}` serves, and its `touches(..)` \
                     does not name its model",
                    one.path
                ))
            })
            .collect()
    }
}
