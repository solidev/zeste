//! The resources an apply writes: an api crate per domain (made, or given
//! the new resources when it was written before), a folder per model with
//! the files of `zeste add resource` (`crate::templates::Resource`, bare)
//! and serializers of every column (`serializers.rs`); then the test of the
//! API (`test_file.rs`), for axum.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use zeste_db::inspect::Inspected;
use zeste_db::migrations::TableState;

use super::serializers::serializers;
use super::test_file::{extend_test, write_test};
use super::{ApiPlan, Written};
use crate::add::write_new;
use crate::inspect::Plan;
use crate::inspect::names::module_of;
use crate::inspect::types::enums;
use crate::names::{ident, krate};
use crate::project::Project;
use crate::templates;
use crate::{Result, RuleArg};

/// The api crates, their resources, and the test of them: the tables the
/// plan models and gives a resource, by domain, those modelled before this
/// apply left as the application made them, and none for those of another
/// database (`[databases]`).
pub fn write(
    project: &Project,
    plan: &Plan,
    api: &ApiPlan,
    inspected: &Inspected,
    modelled_before: &BTreeMap<String, std::path::PathBuf>,
) -> Result {
    let Some(rule) = api.rule() else {
        return Ok(());
    };
    let writing = Writing {
        project,
        plan,
        inspected,
        modelled_before,
        enums: enums(&inspected.state),
        rule,
    };
    let mut by_domain: BTreeMap<String, Vec<&TableState>> = BTreeMap::new();
    for table in &inspected.state.tables {
        if plan.tables.contains_key(&table.name)
            && !api.skip.contains_key(&table.name)
            && !modelled_before.contains_key(&table.name)
            && plan.is_default(&table.name)
        {
            by_domain
                .entry(plan.domain_of(&table.name).to_owned())
                .or_default()
                .push(table);
        }
    }
    let mut written = Vec::new();
    for (domain, tables) in &by_domain {
        written.extend(writing.domain(domain, tables)?);
    }
    if written.is_empty() {
        return Ok(());
    }
    test(project, &written)?;
    if rule != RuleArg::Anyone {
        println!(
            "\nThe resources are for #[rule({})], and this application signs nobody in:\n\
             nobody reaches them until `app()` has its `.auth(..)` (the book,\n\
             \"Authentication\"). app/tests/api.rs signs its requests in itself.",
            rule.name()
        );
    }
    Ok(())
}

/// The resources being written: what each reads.
struct Writing<'a> {
    project: &'a Project,
    plan: &'a Plan,
    inspected: &'a Inspected,
    modelled_before: &'a BTreeMap<String, std::path::PathBuf>,
    enums: BTreeSet<String>,
    rule: RuleArg,
}

impl Writing<'_> {
    /// A domain's resources, and its api crate: made, or, when it has its
    /// API already, its `lib.rs` given the new resources.
    fn domain(&self, domain: &str, tables: &[&TableState]) -> Result<Vec<Written>> {
        let existed = self.project.layers(domain).contains(&"api");
        let dir = self.project.layer_dir(domain, "api");
        if !existed {
            crate::add::layer(self.project, domain, "api")?;
        }
        let models = ident(&krate(domain, "models"));
        let mut written = Vec::new();
        let mut modules = Vec::new();
        for table in tables {
            let model = &self.plan.tables[&table.name].model;
            let module = module_of(self.plan, &table.name);
            written.push(self.resource(&dir, domain, &models, &module, table)?);
            modules.push((module, model.clone()));
        }
        let lib_path = dir.join("src/lib.rs");
        if existed {
            extend_lib(&lib_path, &modules)?;
        } else {
            std::fs::write(&lib_path, lib(domain, &modules, self.rule))?;
        }
        Ok(written)
    }

    /// A table's resource: its folder, with `zeste add resource`'s files
    /// (bare) and serializers of every column; what the test needs of it.
    fn resource(
        &self,
        dir: &Path,
        domain: &str,
        models: &str,
        module: &str,
        table: &TableState,
    ) -> Result<Written> {
        let model = &self.plan.tables[&table.name].model;
        let path = format!("{domain}/{module}");
        let template = templates::Resource {
            model,
            models,
            module,
            path: &path,
            excluded: &[],
            rule: self.rule,
            bare: true,
        };
        let at = dir.join("src").join(module);
        write_new(&at.join("mod.rs"), &template.module())?;
        write_new(
            &at.join("serializers.rs"),
            &serializers(
                table,
                model,
                models,
                &self.enums,
                Some((self.plan, &self.inspected.state, self.modelled_before)),
            )?,
        )?;
        write_new(&at.join("filters.rs"), &template.filters())?;
        write_new(&at.join("views.rs"), &template.views())?;
        let key = table.columns.iter().find(|c| c.primary_key).expect("a key");
        Ok(Written {
            path,
            key: key.name.clone(),
            identity: !key.manual_key,
            generated: table
                .columns
                .iter()
                .filter(|c| c.generated.is_some())
                .map(|c| c.name.clone())
                .collect(),
        })
    }
}

/// The test of the API: given the new resources when the application has
/// it, else written, for axum only.
fn test(project: &Project, written: &[Written]) -> Result {
    let app = project.app_dir()?;
    let manifest = std::fs::read_to_string(app.join("Cargo.toml"))?;
    if app.join("tests/api.rs").exists() {
        extend_test(&app.join("tests/api.rs"), written)?;
    } else if manifest.contains("\"axum\"") {
        write_test(project, written)?;
    } else {
        println!("The test of the API is written for axum: this application is not built with it.");
    }
    Ok(())
}

/// An API crate's `lib.rs`, written before, given new resources.
fn extend_lib(path: &std::path::Path, modules: &[(String, String)]) -> Result {
    let mut source = std::fs::read_to_string(path)?;
    let mut by_hand = Vec::new();
    for (module, model) in modules {
        match crate::edit::mod_insert(&source, module) {
            Ok(out) => source = out,
            Err(why) => by_hand.push(format!("`pub mod {module};` ({why})")),
        }
        let line = format!(".resource::<{module}::{model}Resource>()");
        match crate::edit::chain_insert(&source, "api", &line, &["resource"]) {
            Ok(out) => source = out,
            Err(why) => by_hand.push(format!("`{line}` in `api()` ({why})")),
        }
    }
    std::fs::write(path, &source)?;
    println!("  edited {}", path.display());
    for line in by_hand {
        println!("  NOT edited {}: add by hand {line}", path.display());
    }
    Ok(())
}

/// A new api crate's `lib.rs`: its modules, and `api()` mounting its
/// resources.
fn lib(domain: &str, modules: &[(String, String)], rule: RuleArg) -> String {
    let who = match rule {
        RuleArg::Anyone => "anyone",
        RuleArg::Authenticated => "the users signed in",
        RuleArg::Staff => "the staff",
        RuleArg::Superuser => "the superusers",
    };
    let (mut mods, mut resources) = (String::new(), String::new());
    for (module, model) in modules {
        let _ = writeln!(mods, "pub mod {module};");
        let _ = write!(
            resources,
            "\n        .resource::<{module}::{model}Resource>()"
        );
    }
    format!(
        include_str!("../../../templates/inspect/api-lib.rs"),
        domain = domain,
        who = who,
        modules = mods,
        resources = resources
    )
}
