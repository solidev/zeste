//! Whose key a property is (`x-resource`): a typed key's schema carries its
//! table ([`KEY_TABLE`](zeste_query::KEY_TABLE)), a serializer's its
//! model's; once every resource is in the document, each mark becomes the
//! path of the resource that serves the table.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

/// The extension: the path, in the same document, of the resource a key
/// names an object of, or an object is one of.
pub const RESOURCE: &str = "x-resource";

/// A resource of the document: what it serves, and where.
#[derive(Debug, Clone)]
pub(crate) struct Served {
    pub(crate) table: &'static str,
    /// Its list's path, as the document writes it.
    pub(crate) path: String,
    /// `#[resource(.., main)]`: the one its table's keys name.
    pub(crate) main: bool,
}

/// The schema of a comma-separated list of `item`s: a text, which keeps
/// whose keys they are.
#[doc(hidden)]
pub fn listed(item: &Value) -> Value {
    let mut list = serde_json::json!({ "type": "string" });
    if let Some(table) = item.get(zeste_query::KEY_TABLE) {
        list[zeste_query::KEY_TABLE] = table.clone();
    }
    list
}

/// The path that answers for each table, by the table's hash.
pub(crate) type Named = BTreeMap<u64, String>;

/// `schema` marked with the table `table`, a model's: what a serializer's
/// derive writes on its object.
#[doc(hidden)]
pub fn mark(schema: &mut Value, table: &str) {
    schema[zeste_query::KEY_TABLE] = Value::from(zeste_query::table_hash(table));
}

/// The resource each table's keys name: the only one that serves it, or
/// the one that says `main`. `seen` says which resources are there, by
/// their path.
pub(crate) fn named(served: &[Served], seen: impl Fn(&str) -> bool) -> Named {
    let chosen = served.iter().filter(|one| {
        let alone = served.iter().filter(|s| s.table == one.table).count() == 1;
        alone || one.main
    });
    chosen
        .filter(|one| seen(&one.path))
        .map(|one| (zeste_query::table_hash(one.table), one.path.clone()))
        .collect()
}

/// The mark of an object of the document, if it has one, made into the
/// path of its resource; nothing where no resource serves the table.
pub(crate) fn name(map: &mut Map<String, Value>, named: &Named) {
    let Some(mark) = map.remove(zeste_query::KEY_TABLE) else {
        return;
    };
    if let Some(path) = mark.as_u64().and_then(|table| named.get(&table)) {
        map.insert(RESOURCE.to_owned(), Value::from(path.as_str()));
    }
}

/// What `zeste check` says of the tables served by several resources: two
/// that say `main` (refused), none (told: their keys name no resource).
pub(crate) fn problems(served: &[Served]) -> (Vec<String>, Vec<String>) {
    let (mut problems, mut warnings) = (Vec::new(), Vec::new());
    let tables: BTreeSet<&str> = served.iter().map(|one| one.table).collect();
    for table in tables {
        let of: Vec<&Served> = served.iter().filter(|one| one.table == table).collect();
        let paths = |of: &[&Served]| {
            let paths: Vec<String> = of.iter().map(|one| format!("`{}`", one.path)).collect();
            paths.join(", ")
        };
        let main: Vec<&Served> = of.iter().copied().filter(|one| one.main).collect();
        match main.len() {
            0 if of.len() > 1 => warnings.push(format!(
                "{} serve the table `{table}`: the OpenAPI document does not say which one \
                 its keys name (`x-resource`): write `main` in the `#[resource(..)]` of one",
                paths(&of)
            )),
            0 | 1 => {}
            _ => problems.push(format!(
                "{} say `main` for the table `{table}`: one resource of a table does",
                paths(&main)
            )),
        }
    }
    (problems, warnings)
}
