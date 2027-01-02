//! The document cut: by domain, and by who asks.
//!
//! The whole document ([`Documents::full`]) says every operation and who
//! may call it (`x-allowed`). The one served to a user
//! ([`Documents::for_user`]) keeps only the operations the rules let that
//! user call, so that an anonymous reader sees only what anyone may call;
//! and a domain's ([`Documents::domain`]) only its own paths. Each keeps
//! the components its operations use, wherever they were defined (a
//! domain's outputs nest other domains'), and no other.
//!
//! The fields a user may not read are left out of the one served to
//! them: those `readable(..)` keeps from them, in every schema, and those
//! the mode of the rule that lets them in hides (`#[mode(.., hide(..))]`),
//! in a copy of the output's schema for that operation
//! (`StationOut_without_sales`).

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::touched;
use super::whose::{self, Named, Served};
use super::{Group, HIDDEN, READABLE};
use crate::auth::Identity;
use crate::fields::Readable;
use crate::permissions::group_matches;

/// The methods of a path item: its other keys are not operations.
pub(super) const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

/// An application's OpenAPI document, whole, and cut by domain and by
/// user: what [`Application::documents`](crate::Application::documents)
/// gives.
#[derive(Debug, Clone)]
pub struct Documents {
    /// The document with zeste's marks: who may read a field, what a mode
    /// hides.
    raw: Value,
    full: Value,
    groups: Vec<Group>,
    readable: Vec<Readable>,
    /// The resources, by the tables they serve.
    served: Vec<Served>,
}

impl Documents {
    pub(crate) fn new(
        raw: Value,
        groups: Vec<Group>,
        readable: Vec<Readable>,
        served: Vec<Served>,
    ) -> Documents {
        let mut full = raw.clone();
        strip(&mut full, &whose::named(&served, |_| true));
        Documents {
            raw,
            full,
            groups,
            readable,
            served,
        }
    }

    /// The whole document: every operation, whoever may call it (what
    /// `zeste openapi` writes).
    pub fn full(&self) -> &Value {
        &self.full
    }

    /// The document with zeste's marks.
    pub(super) fn raw(&self) -> &Value {
        &self.raw
    }

    /// The resources, by the tables they serve.
    pub(super) fn served(&self) -> &[Served] {
        &self.served
    }

    /// What `zeste check` says of the resources' tables (several resources
    /// of one, a `touches(..)` of a table without any): what
    /// it refuses, and what it warns of.
    pub(crate) fn served_problems(&self) -> (Vec<String>, Vec<String>) {
        let (mut problems, warnings) = whose::problems(&self.served);
        problems.extend(touched::problems(&self.raw, &self.served));
        (problems, warnings)
    }

    /// The same, taken.
    pub fn into_full(self) -> Value {
        self.full
    }

    /// The domains and the plugins' groups, by name, with their titles,
    /// in the document's order: each one has a document of its own
    /// ([`Documents::domain`]).
    pub fn domains(&self) -> Vec<(&str, &str)> {
        self.groups
            .iter()
            .filter(|group| !group.name.is_empty())
            .map(|group| (group.name.as_str(), group.title.as_str()))
            .collect()
    }

    /// One domain's document, whoever may call its operations: `None` for
    /// a name that is no domain's (nor a plugin's group's).
    pub fn domain(&self, name: &str) -> Option<Value> {
        let group = self.group(name)?;
        Some(self.cut(Some(group), None))
    }

    /// The document `user` sees (`None`: an anonymous request): only the
    /// operations the rules let them call.
    pub fn for_user(&self, user: Option<&Identity>) -> Value {
        self.cut(None, Some(user))
    }

    /// One domain's document, as `user` sees it.
    pub fn domain_for_user(&self, name: &str, user: Option<&Identity>) -> Option<Value> {
        let group = self.group(name)?;
        Some(self.cut(Some(group), Some(user)))
    }

    fn group(&self, name: &str) -> Option<&Group> {
        self.groups
            .iter()
            .find(|group| !name.is_empty() && group.name == name)
    }

    /// The document with only the operations of `group` (all of them
    /// without one) that `user` may call (any user, without one), and what
    /// they use.
    fn cut(&self, group: Option<&Group>, user: Option<Option<&Identity>>) -> Value {
        let mut document = self.raw.clone();
        if let Some(user) = user {
            self.hide_fields(&mut document, user);
        }
        let named = whose::named(&self.served, |path| match user {
            None => true,
            Some(user) => sees(&self.raw, path, user),
        });
        strip(&mut document, &named);
        let paths = kept_paths(&mut document, group, user);
        let (tags, schemes) = used(&paths);
        retain_tags(&mut document, &tags);
        let schemas = reached(&mut document, &paths);
        document["paths"] = Value::Object(paths);
        if let Some(components) = document["components"].as_object_mut() {
            set_components(components, schemas, &schemes);
        }
        if let Some(group) = group
            && let Some(title) = document["info"]["title"].as_str()
        {
            document["info"]["title"] = Value::String(format!("{title}: {}", group.title));
        }
        document
    }
}

/// The paths of `document`, each with the operations kept (of `group`,
/// that `user` may call), those left without one left out: moved out of
/// the copy, not copied again.
fn kept_paths(
    document: &mut Value,
    group: Option<&Group>,
    user: Option<Option<&Identity>>,
) -> Map<String, Value> {
    let mut paths = Map::new();
    if let Some(Value::Object(all)) = document.get_mut("paths").map(Value::take) {
        for (path, item) in all {
            let Value::Object(item) = item else {
                continue;
            };
            let kept: Map<String, Value> = item
                .into_iter()
                .filter(|(key, operation)| {
                    !METHODS.contains(&key.as_str()) || keeps(operation, group, user)
                })
                .collect();
            if kept.keys().any(|key| METHODS.contains(&key.as_str())) {
                paths.insert(path, Value::Object(kept));
            }
        }
    }
    paths
}

/// Is `operation` kept: one of `group`'s tags, and one `user` may call?
fn keeps(operation: &Value, group: Option<&Group>, user: Option<Option<&Identity>>) -> bool {
    if let Some(group) = group {
        let tags = operation["tags"].as_array();
        let in_group = tags.is_some_and(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .any(|tag| group.tags.iter().any(|t| t == tag))
        });
        if !in_group {
            return false;
        }
    }
    match user {
        None => true,
        Some(user) => may_call(operation, user),
    }
}

/// The tags the operations of `paths` use, and their security schemes.
fn used(paths: &Map<String, Value>) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut used = BTreeSet::new();
    let mut schemes = BTreeSet::new();
    for item in paths.values() {
        for (key, operation) in item.as_object().into_iter().flatten() {
            if !METHODS.contains(&key.as_str()) {
                continue;
            }
            for tag in operation["tags"].as_array().into_iter().flatten() {
                if let Some(tag) = tag.as_str() {
                    used.insert(tag.to_owned());
                }
            }
            for requirement in operation["security"].as_array().into_iter().flatten() {
                for name in requirement
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, _)| k)
                {
                    schemes.insert(name.clone());
                }
            }
        }
    }
    (used, schemes)
}

/// Keeps the tags `used`, and the groups that still hold one.
fn retain_tags(document: &mut Value, used: &BTreeSet<String>) {
    if let Some(tags) = document["tags"].as_array_mut() {
        tags.retain(|tag| tag["name"].as_str().is_some_and(|name| used.contains(name)));
    }
    if let Some(groups) = document["x-tagGroups"].as_array_mut() {
        for entry in groups.iter_mut() {
            if let Some(tags) = entry["tags"].as_array_mut() {
                tags.retain(|tag| tag.as_str().is_some_and(|name| used.contains(name)));
            }
        }
        groups.retain(|entry| entry["tags"].as_array().is_some_and(|t| !t.is_empty()));
    }
}

/// The schemas the operations of `paths` reach, through each other: taken
/// out of `document`'s components.
fn reached(document: &mut Value, paths: &Map<String, Value>) -> Map<String, Value> {
    let schemas = match document.pointer_mut("/components/schemas").map(Value::take) {
        Some(Value::Object(schemas)) => schemas,
        _ => Map::new(),
    };
    let mut reached = BTreeSet::new();
    let mut pending = Vec::new();
    for item in paths.values() {
        references(item, &mut pending);
    }
    while let Some(name) = pending.pop() {
        if !reached.insert(name.clone()) {
            continue;
        }
        if let Some(schema) = schemas.get(&name) {
            references(schema, &mut pending);
        }
    }
    schemas
        .into_iter()
        .filter(|(name, _)| reached.contains(name))
        .collect()
}

/// The components kept: the `schemas` reached, the security schemes
/// used (none: no `securitySchemes`).
fn set_components(
    components: &mut Map<String, Value>,
    schemas: Map<String, Value>,
    schemes: &BTreeSet<String>,
) {
    components.insert("schemas".to_owned(), Value::Object(schemas));
    let security: Map<String, Value> = components
        .get("securitySchemes")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(name, _)| schemes.contains(*name))
        .map(|(name, scheme)| (name.clone(), scheme.clone()))
        .collect();
    match security.is_empty() {
        true => components.remove("securitySchemes"),
        false => components.insert("securitySchemes".to_owned(), Value::Object(security)),
    };
}

impl Documents {
    /// Leaves out of `document` the fields `user` may not read: those
    /// `readable(..)` keeps from them, and those the mode of each
    /// operation hides from them.
    fn hide_fields(&self, document: &mut Value, user: Option<&Identity>) {
        let mut schemas = match document["components"]["schemas"].as_object_mut() {
            Some(schemas) => std::mem::take(schemas),
            None => return,
        };
        for schema in schemas.values_mut() {
            unreadable(schema, &self.readable, user);
        }
        for item in document["paths"].as_object_mut().into_iter().flatten() {
            for operation in item.1.as_object_mut().into_iter().flatten() {
                hide_in(operation.1, user, &mut schemas);
            }
        }
        document["components"]["schemas"] = Value::Object(schemas);
    }
}

/// May `user` call something of the resource at `path`? A document names
/// no resource its reader cannot open.
fn sees(document: &Value, path: &str, user: Option<&Identity>) -> bool {
    let under = format!("{}/", path.trim_end_matches('/'));
    let paths = document["paths"].as_object().into_iter().flatten();
    paths
        .filter(|(at, _)| *at == path || at.starts_with(&under))
        .filter_map(|(_, item)| item.as_object())
        .flatten()
        .any(|(key, operation)| METHODS.contains(&key.as_str()) && may_call(operation, user))
}

/// zeste's marks taken out, a table's made its resource's path.
fn strip(value: &mut Value, named: &Named) {
    match value {
        Value::Object(map) => {
            // Looked for before removed: most objects have none, and a
            // look-up hashes the key.
            if map.keys().any(|key| key.starts_with("x-zeste-")) {
                map.remove(READABLE);
                map.remove(HIDDEN);
                map.remove(crate::sse::NAMES);
                whose::name(map, named);
                touched::name(map, named);
            }
            map.values_mut().for_each(|value| strip(value, named));
        }
        Value::Array(items) => items.iter_mut().for_each(|item| strip(item, named)),
        _ => {}
    }
}

/// The properties of `schema` (and of the schemas inside it) that `user`
/// may not read, left out.
fn unreadable(schema: &mut Value, rules: &[Readable], user: Option<&Identity>) {
    match schema {
        Value::Object(map) => {
            let mut gone = Vec::new();
            if let Some(Value::Object(properties)) = map.get_mut("properties") {
                properties.retain(|name, property| {
                    let rule = property[READABLE]
                        .as_u64()
                        .and_then(|i| rules.get(i as usize));
                    let keep = rule.is_none_or(|rule| rule(user));
                    if !keep {
                        gone.push(name.clone());
                    }
                    keep
                });
            }
            if let Some(Value::Array(required)) = map.get_mut("required") {
                required.retain(|name| !name.as_str().is_some_and(|n| gone.iter().any(|g| g == n)));
            }
            for value in map.values_mut() {
                unreadable(value, rules, user);
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| unreadable(item, rules, user)),
        _ => {}
    }
}

/// The fields the mode of the rule that lets `user` call `operation`
/// hides, left out of its answer: its schema a copy without them.
fn hide_in(operation: &mut Value, user: Option<&Identity>, schemas: &mut Map<String, Value>) {
    let fields: Vec<String> = operation[HIDDEN]
        .as_array()
        .and_then(|rules| {
            rules
                .iter()
                .find(|rule| rule[0].as_str().is_some_and(|who| admits(who, user)))
        })
        .and_then(|rule| rule[1].as_array())
        .map(|fields| {
            fields
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if fields.is_empty() {
        return;
    }
    for code in ["200", "201"] {
        let pointer = format!("/responses/{code}/content/application~1json/schema");
        if let Some(schema) = operation.pointer_mut(&pointer) {
            replace_references(schema, &mut |name| without(name, &fields, schemas));
        }
    }
}

/// The component `name` without the fields `paths` names
/// (`client_details.siret` inside a nested one): a copy, named after
/// them. A page's are its results'.
fn without(name: &str, paths: &[String], schemas: &mut Map<String, Value>) -> String {
    let copy = format!("{name}_without_{}", paths.join("_").replace('.', "_"));
    if schemas.contains_key(&copy) {
        return copy;
    }
    let Some(mut schema) = schemas.get(name).cloned() else {
        return name.to_owned();
    };
    if (name.starts_with("Page_of_") || name.contains("_page_of_"))
        && let Some(items) = schema.pointer_mut("/properties/results/items")
    {
        replace_references(items, &mut |inner| without(inner, paths, schemas));
    } else {
        let (here, inside): (Vec<&String>, Vec<&String>) =
            paths.iter().partition(|path| !path.contains('.'));
        if let Some(Value::Object(properties)) = schema.get_mut("properties") {
            properties.retain(|field, _| !here.contains(&field));
            let mut by_field: Vec<(String, Vec<String>)> = Vec::new();
            for path in inside {
                let (field, rest) = path.split_once('.').unwrap_or((path, ""));
                match by_field.iter_mut().find(|(f, _)| f == field) {
                    Some((_, rests)) => rests.push(rest.to_owned()),
                    None => by_field.push((field.to_owned(), vec![rest.to_owned()])),
                }
            }
            for (field, rests) in by_field {
                if let Some(property) = properties.get_mut(&field) {
                    replace_references(property, &mut |inner| without(inner, &rests, schemas));
                }
            }
        }
        if let Some(Value::Array(required)) = schema.get_mut("required") {
            required.retain(|field| !field.as_str().is_some_and(|f| here.iter().any(|h| *h == f)));
        }
    }
    schemas.insert(copy.clone(), schema);
    copy
}

/// Every reference to a component in `value`, to the one `to` names
/// instead.
fn replace_references(value: &mut Value, to: &mut dyn FnMut(&str) -> String) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                if key == "$ref" {
                    if let Some(name) = inner
                        .as_str()
                        .and_then(|r| r.strip_prefix("#/components/schemas/"))
                    {
                        let name = to(name);
                        *inner = Value::String(format!("#/components/schemas/{name}"));
                    }
                } else {
                    replace_references(inner, to);
                }
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| replace_references(item, to)),
        _ => {}
    }
}

/// Whether the rules, as the operation's `x-allowed` says them, let
/// `user` call it: as [`Who::accepts`](crate::Who::accepts) decides. An
/// operation that does not say it is nobody's.
fn may_call(operation: &Value, user: Option<&Identity>) -> bool {
    let Some(allowed) = operation["x-allowed"].as_array() else {
        return false;
    };
    allowed
        .iter()
        .filter_map(Value::as_str)
        .any(|who| admits(who, user))
}

/// Does `who`, as `x-allowed` writes it, let `user` in?
pub(crate) fn admits(who: &str, user: Option<&Identity>) -> bool {
    match (who, user) {
        ("anyone", _) => true,
        (_, None) => false,
        ("authenticated", Some(_)) => true,
        ("staff", Some(user)) => user.is_staff,
        ("superuser", Some(user)) => user.is_superuser,
        (other, Some(user)) => other
            .strip_prefix("group(")
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|patterns| {
                patterns.split(',').map(str::trim).any(|pattern| {
                    user.groups
                        .iter()
                        .any(|group| group_matches(pattern, group))
                })
            }),
    }
}

/// Whether `who` is one of the names `x-allowed` holds.
pub(crate) fn is_known(who: &str) -> bool {
    matches!(who, "anyone" | "authenticated" | "staff" | "superuser")
        || who.starts_with("group(") && who.ends_with(')')
}

/// The components `value` refers to, by name, added to `out`.
fn references(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                if key == "$ref"
                    && let Some(name) = inner
                        .as_str()
                        .and_then(|r| r.strip_prefix("#/components/schemas/"))
                {
                    out.push(name.to_owned());
                } else {
                    references(inner, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| references(item, out)),
        _ => {}
    }
}
