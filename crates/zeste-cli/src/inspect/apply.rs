//! `zeste inspect --apply`: the plan read and checked, then the models
//! written domain by domain (`apply/models.rs`, with `model_source.rs` and
//! `lib_file.rs`), the rules of the rules file given to the models kept
//! (`rules::rules_on_kept`), the foreign tables (`foreign::write_foreign`),
//! the tests that read and copy the rows (`written_tests.rs`), the API
//! (`api.rs`); last, `cargo fmt` on what was written.

use std::path::Path;

use zeste_db::inspect::Inspected;

use super::check::{check, modelled_tables};
use super::foreign::write_foreign;
use super::rules::Rules;
use super::rules::rules_on_kept;
use super::written_tests::{write_copy_test, write_read_test};
use super::{Plan, api};
use crate::project::Project;
use crate::{InspectArgs, NewArgs, Result, ServeWith};

mod models;

use models::write_models;

/// `--apply`: the plan read, checked against the database (and the
/// project, when it is applied into one) before anything is written, then
/// the models, the rules on the models kept, the foreign tables, the
/// tests, the API, in that order; then `cargo fmt`.
pub(super) fn apply(args: &InspectArgs, file: &Path, inspected: &Inspected) -> Result {
    let mut plan = Plan::parse(&std::fs::read_to_string(file)?)?;
    if let Some(rules) = &args.rules {
        plan.rules = Rules::read(rules)?;
    }
    let found = match &args.new {
        Some(_) => None,
        None => Some(Project::find()?),
    };
    let errors = check(&plan, inspected, found.as_ref());
    if !errors.is_empty() {
        return Err(format!(
            "the plan cannot be applied, nothing is written:\n  {}",
            errors.join("\n  ")
        )
        .into());
    }
    let project = match found {
        Some(project) => project,
        None => new_project(args)?,
    };
    let have = modelled_tables(&project);
    if !have.is_empty() {
        println!(
            "{} tables of the plan have their model already: kept as they are.",
            plan.tables.keys().filter(|t| have.contains_key(*t)).count()
        );
    }
    let written = write_models(&project, &plan, inspected, &have)?;
    if !plan.rules.is_empty() {
        rules_on_kept(&plan, &have)?;
    }
    write_foreign(&project, &plan, inspected, &have, args.rules.as_deref())?;
    if written.decimal {
        enable_feature(&project, "decimal")?;
    }
    if written.vector {
        enable_feature(&project, "vector")?;
    }
    write_tests(&project, &plan, inspected, &written)?;
    if let Some(api) = &plan.api {
        // Resources for the tables this apply modelled only: those modelled
        // before have the API the application gave them, under whatever
        // names it chose.
        api::write(&project, &plan, api, inspected, &have)?;
    }
    // What was written is generated text: formatted as the rest of the
    // code is, so that a later `cargo fmt` changes nothing.
    crate::project::format(&project.root);
    println!(
        "\n{} models in {} domains. Next:\n  zeste make\n  zeste check\n  \
         zeste dbcheck --database <the database>\n  zeste constraints --database <the database>",
        plan.tables.len(),
        written.domains
    );
    Ok(())
}

/// `--new FOLDER`: the project `zeste new` makes there, with no domain.
fn new_project(args: &InspectArgs) -> Result<Project> {
    let path = args.new.as_ref().expect("--new");
    crate::new::run(&NewArgs {
        path: path.clone(),
        web: args.web,
        domains: Vec::new(),
        serve: ServeWith::Zeste,
        zeste: args.zeste.clone(),
        zeste_git: args.zeste_git.clone(),
        title: args.title.clone(),
    })?;
    let root = match path.is_absolute() {
        true => path.clone(),
        false => std::env::current_dir()?.join(path),
    };
    Ok(Project {
        crates: root.join("crates"),
        root,
        app: "app".to_owned(),
    })
}

/// The tests of the rows (`written_tests.rs`), for the models this apply
/// wrote.
fn write_tests(project: &Project, plan: &Plan, inspected: &Inspected, written: &Written) -> Result {
    let models: Vec<(String, String)> = written
        .models
        .iter()
        .map(|(krate, model, _)| (krate.clone(), model.clone()))
        .collect();
    if !models.is_empty() {
        write_read_test(project, plan, &models)?;
        write_copy_test(project, inspected, &written.models)?;
    }
    Ok(())
}

/// What `write_models` wrote: what the rest of the apply needs.
struct Written {
    domains: usize,
    decimal: bool,
    /// A model has a pgvector index: zeste's feature `vector`.
    vector: bool,
    /// (crate, struct, table) of every model.
    models: Vec<(String, String, String)>,
}

/// The workspace's `zeste` gets a feature.
fn enable_feature(project: &Project, feature: &str) -> Result {
    let manifest = project.root.join("Cargo.toml");
    let mut document: toml_edit::DocumentMut = std::fs::read_to_string(&manifest)?.parse()?;
    let zeste = &mut document["workspace"]["dependencies"]["zeste"];
    let table = zeste
        .as_inline_table_mut()
        .ok_or("[workspace.dependencies] zeste is not an inline table")?;
    let mut features = toml_edit::Array::new();
    if let Some(existing) = table.get("features").and_then(|f| f.as_array()) {
        for f in existing {
            features.push(f.as_str().unwrap_or_default());
        }
    }
    if !features.iter().any(|f| f.as_str() == Some(feature)) {
        features.push(feature);
    }
    table.insert("features", toml_edit::Value::Array(features));
    table.fmt();
    std::fs::write(&manifest, document.to_string())?;
    println!("  edited Cargo.toml (zeste's feature {feature})");
    Ok(())
}
