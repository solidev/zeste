//! What `--apply` refuses, all at once, before anything is written
//! (`check`), and the tables a project's models describe already
//! (`modelled_tables`: `table = "…"` in a `#[model(…)]`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use zeste_db::inspect::Inspected;

use super::names::{field, module_of};
use super::types::{cannot, link_of};
use super::{Plan, TablePlan};
use crate::add::rust_files;
use crate::names::{check_domain, check_model};
use crate::project::Project;

/// What `--apply` refuses, all at once: each check in turn, its errors in
/// the order they are said.
pub(super) fn check(plan: &Plan, inspected: &Inspected, project: Option<&Project>) -> Vec<String> {
    let mut errors = tables(plan, inspected);
    errors.extend(domain_names(plan));
    let mut structs: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for (table, entry) in &plan.tables {
        errors.extend(entry_errors(plan, inspected, table, entry, &mut structs));
    }
    errors.extend(domains(plan));
    errors.extend(super::databases::check(plan, inspected));
    errors.extend(objects(plan, inspected));
    if let Some(api) = &plan.api {
        errors.extend(api.check(plan, inspected));
    }
    if let Some(project) = project {
        errors.extend(modelled_elsewhere(plan, project));
        errors.extend(files_there(plan, project));
    }
    errors
}

/// The tables of the database and those of the plan: each in the other.
fn tables(plan: &Plan, inspected: &Inspected) -> Vec<String> {
    let mut errors = Vec::new();
    let in_database: BTreeSet<&str> = inspected
        .state
        .tables
        .iter()
        .map(|t| t.name.as_str())
        .chain(inspected.left_out.iter().map(|(t, _)| t.as_str()))
        .collect();
    for table in in_database.iter() {
        if !plan.tables.contains_key(*table) && !plan.skip.contains_key(*table) {
            errors.push(format!(
                "{table} is in the database and not in the plan: `zeste inspect --update <plan>` \
                 adds it"
            ));
        }
    }
    // What [skip] names may also be an extension or an object of the
    // database, left out as a table is.
    let other_names: BTreeSet<&str> = inspected
        .state
        .extensions
        .iter()
        .map(String::as_str)
        .chain(inspected.state.objects.iter().map(|o| o.name.as_str()))
        .collect();
    for table in plan.tables.keys().chain(plan.skip.keys()) {
        let skipped_other = plan.skip.contains_key(table) && other_names.contains(table.as_str());
        if !in_database.contains(table.as_str()) && !skipped_other {
            errors.push(format!("{table} is in the plan and not in the database"));
        }
    }
    errors
}

/// A domain's name refused: said once, with how many tables have it.
fn domain_names(plan: &Plan) -> Vec<String> {
    let mut domains: BTreeMap<&str, usize> = BTreeMap::new();
    for table in plan.tables.keys() {
        *domains.entry(plan.domain_of(table)).or_default() += 1;
    }
    domains
        .into_iter()
        .filter_map(|(domain, tables)| {
            let refused = check_domain(domain).err()?;
            let s = if tables == 1 { "" } else { "s" };
            Some(format!("{refused} (the domain of {tables} table{s})"))
        })
        .collect()
}

/// A table of `[tables]`: its model's name, a struct
/// named twice in a domain (`structs`, filled as the tables are seen), a
/// table that cannot be modelled, its `m2m`.
fn entry_errors<'a>(
    plan: &'a Plan,
    inspected: &Inspected,
    table: &'a str,
    entry: &'a TablePlan,
    structs: &mut BTreeMap<(&'a str, &'a str), &'a str>,
) -> Vec<String> {
    let mut errors = Vec::new();
    let domain = plan.domain_of(table);
    if let Err(e) = check_model(&entry.model) {
        errors.push(format!("{table}: {e}"));
    }
    if let Some(other) = structs.insert((domain, &entry.model), table) {
        errors.push(format!(
            "{table} and {other} are both {} in {domain}",
            entry.model
        ));
    }
    if let Some(state) = inspected.state.table(table)
        && let Some(why) = cannot(inspected, state)
    {
        errors.push(format!("{table} cannot be modelled: {why}"));
    }
    if let Some(m2m) = &entry.m2m {
        errors.extend(m2m_errors(plan, inspected, table, m2m, domain));
    }
    errors
}

/// A link table's `m2m = "Model.relation"`: the table is one, the model is
/// that of its first key, both ends modelled in its domain, the relation a
/// name.
fn m2m_errors(
    plan: &Plan,
    inspected: &Inspected,
    table: &str,
    m2m: &str,
    domain: &str,
) -> Vec<String> {
    let Some((model, relation)) = m2m.split_once('.') else {
        return vec![format!("{table}: m2m is `Model.relation`")];
    };
    let Some((from, to)) = inspected.state.table(table).and_then(link_of) else {
        return vec![format!(
            "{table}: not a link table (a key, two keys, the pair unique), m2m \
             cannot be"
        )];
    };
    let mut errors = Vec::new();
    let from_table = &from.references.as_ref().unwrap().table;
    let to_table = &to.references.as_ref().unwrap().table;
    match plan.tables.get(from_table) {
        Some(owner) if owner.model == model => {}
        _ => errors.push(format!(
            "{table}: m2m is on the model of {from_table}, its first key"
        )),
    }
    for end in [from_table, to_table] {
        if !plan.tables.contains_key(end) || plan.domain_of(end) != domain {
            errors.push(format!("{table}: m2m needs {end} modelled in {domain}"));
        }
    }
    if field(relation).is_err() {
        errors.push(format!("{table}: `{relation}` is not a relation's name"));
    }
    errors
}

/// The domains `[objects]` and `[extensions]` give: domains of the plan's
/// tables.
fn domains(plan: &Plan) -> Vec<String> {
    let mut errors = Vec::new();
    let domains: BTreeSet<&str> = plan.tables.keys().map(|t| plan.domain_of(t)).collect();
    for (name, wanted) in plan
        .objects
        .iter()
        .map(|(n, d)| (n, vec![d.clone()]))
        .chain(plan.extensions.iter().map(|(n, d)| (n, d.clone())))
    {
        for domain in wanted {
            if !domains.contains(domain.as_str()) {
                errors.push(format!("{name}: {domain} is not a domain of the plan"));
            }
        }
    }
    errors
}

/// The objects and the extensions of the database: each in the plan.
fn objects(plan: &Plan, inspected: &Inspected) -> Vec<String> {
    let mut errors = Vec::new();
    // An object or an extension may be left out by naming it in [skip], as a
    // table is: a project that ports part of a database does not create what
    // only the other parts use (a `vector` extension, for a
    // classification).
    for object in &inspected.state.objects {
        if !plan.objects.contains_key(&object.name) && !plan.skip.contains_key(&object.name) {
            errors.push(format!(
                "{}: in the database, not in [objects]",
                object.name
            ));
        }
    }
    for extension in &inspected.state.extensions {
        if !plan.extensions.contains_key(extension) && !plan.skip.contains_key(extension) {
            errors.push(format!("{extension}: in the database, not in [extensions]"));
        }
    }
    errors
}

/// In a project, what it models already is kept, and only the rest is
/// written: a table modelled in another domain than the plan's is a
/// contradiction.
fn modelled_elsewhere(plan: &Plan, project: &Project) -> Vec<String> {
    let mut errors = Vec::new();
    for (table, file) in modelled_tables(project, plan) {
        if !plan.tables.contains_key(&table) {
            continue;
        }
        let domain = plan.domain_of(&table);
        if !file.starts_with(project.layer_dir(domain, "models")) {
            errors.push(format!(
                "{table} has a model in {}, and the plan puts it in {domain}",
                file.display()
            ));
        }
    }
    errors
}

/// The files of the models to write that are there already, without the
/// table's model: said before anything is written, since a file is never
/// overwritten.
fn files_there(plan: &Plan, project: &Project) -> Vec<String> {
    let have = modelled_tables(project, plan);
    plan.tables
        .keys()
        .filter(|table| !have.contains_key(*table))
        .filter_map(|table| {
            let src = project
                .layer_dir(plan.domain_of(table), "models")
                .join("src");
            let file = src.join(format!("{}.rs", module_of(plan, table)));
            file.exists().then(|| {
                format!(
                    "{table}: its model's file, {}, exists without a model of this table: \
                     rename that file, or give the table another domain",
                    file.display()
                )
            })
        })
        .collect()
}

/// The tables the project's models already describe, in the database the
/// plan gives each: `table = "…"` in a `#[model(…)]`. The table of that
/// name in another database (`database = "…"`) is another table.
pub(super) fn modelled_tables(project: &Project, plan: &Plan) -> BTreeMap<String, PathBuf> {
    let mut out = BTreeMap::new();
    for domain in project.domains() {
        let src = project.layer_dir(&domain, "models").join("src");
        for file in rust_files(&src) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            for (table, database) in models_of(&text) {
                if database == plan.database_of(plan.domain_of(&table)) {
                    out.insert(table, file.clone());
                }
            }
        }
    }
    out
}

/// The tables of a file's models, each with its database.
pub(super) fn models_of(source: &str) -> Vec<(String, String)> {
    let Ok(syntax) = syn::parse_file(source) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in syntax.items {
        let syn::Item::Struct(item) = item else {
            continue;
        };
        let (mut table, mut database) = (None, super::databases::DEFAULT.to_owned());
        for attr in item.attrs.iter().filter(|a| a.path().is_ident("model")) {
            let _ = attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("table") {
                    table = Some(meta.value()?.parse::<syn::LitStr>()?.value());
                } else if meta.path.is_ident("database") {
                    database = meta.value()?.parse::<syn::LitStr>()?.value();
                } else if meta.input.peek(syn::Token![=]) {
                    let _: syn::Expr = meta.value()?.parse()?;
                } else if meta.input.peek(syn::token::Paren) {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    let _: proc_macro2::TokenStream = content.parse()?;
                }
                Ok(())
            });
        }
        out.extend(table.map(|table| (table, database)));
    }
    out
}
