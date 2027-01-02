//! The models an apply writes: a file per table (`model_source.rs`), a
//! domain at a time, and each domain's `lib.rs` (`lib_file.rs`): written
//! whole for a new models crate, with the SQL of the objects its first
//! migration creates; given the new models in one written before.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use zeste_db::inspect::Inspected;
use zeste_db::migrations::TableState;

use super::Written;
use crate::Result;
use crate::add::write_new;
use crate::inspect::Plan;
use crate::inspect::databases::DEFAULT;
use crate::inspect::lib_file::{extend_lib, extend_lib_with_enums, lib_source};
use crate::inspect::model_source::model_source;
use crate::inspect::names::{module_name, module_of};
use crate::inspect::types::enums;
use crate::names::{ident, krate};
use crate::project::Project;

/// The models of the plan's tables, domain by domain; in a project that
/// models a table already, that table is left as it is.
pub(super) fn write_models(
    project: &Project,
    plan: &Plan,
    inspected: &Inspected,
    have: &BTreeMap<String, PathBuf>,
) -> Result<Written> {
    let state = &inspected.state;
    let mut by_domain: BTreeMap<String, Vec<&TableState>> = BTreeMap::new();
    for table in &state.tables {
        if plan.tables.contains_key(&table.name) {
            by_domain
                .entry(plan.domain_of(&table.name).to_owned())
                .or_default()
                .push(table);
        }
    }
    let models = Models {
        project,
        plan,
        inspected,
        have,
        enums: enums(state),
    };
    let mut written = Written {
        domains: by_domain.len(),
        decimal: false,
        vector: false,
        models: Vec::new(),
    };
    for (domain, tables) in &by_domain {
        models.domain(domain, tables, &mut written)?;
    }
    Ok(written)
}

/// The models being written: what each reads.
struct Models<'a> {
    project: &'a Project,
    plan: &'a Plan,
    inspected: &'a Inspected,
    have: &'a BTreeMap<String, PathBuf>,
    enums: BTreeSet<String>,
}

impl Models<'_> {
    /// A domain's models: a file each, and its `lib.rs`, written whole for
    /// a new models crate, given the new models in one written before. In a
    /// project that has the domain already, only the tables it does not
    /// model yet are written: the rest of the domain is the application's,
    /// edited since.
    fn domain(&self, domain: &str, tables: &[&TableState], written: &mut Written) -> Result {
        let project = self.project;
        let existed = project.layers(domain).contains(&"models");
        let dir = project.layer_dir(domain, "models");
        let tables: Vec<&&TableState> = tables
            .iter()
            .filter(|table| !self.have.contains_key(&table.name))
            .collect();
        if tables.is_empty() {
            return Ok(());
        }
        if !existed {
            match self.plan.database_of(domain) {
                DEFAULT => crate::add::layer(project, domain, "models")?,
                _ => crate::add::unmounted_layer(project, domain, "models")?,
            }
        }
        let mut modules = Vec::new();
        for table in tables {
            let entry = &self.plan.tables[&table.name];
            let module = module_of(self.plan, &table.name);
            let source = model_source(
                self.plan,
                self.inspected,
                table,
                domain,
                &self.enums,
                self.have,
            )?;
            written.decimal |= source.decimal;
            written.vector |= source.vector;
            write_new(&dir.join("src").join(format!("{module}.rs")), &source.text)?;
            modules.push((module, entry.model.clone()));
            written.models.push((
                ident(&krate(domain, "models")),
                entry.model.clone(),
                table.name.clone(),
            ));
        }
        let lib = dir.join("src/lib.rs");
        match existed {
            true => extend_lib(&lib, &modules)?,
            false => self.lib(domain, &dir, &modules)?,
        }
        self.enums(domain, &dir, &lib)
    }

    /// The enumerated types the plan gives the domain, as Rust enums in its
    /// `enums.rs`, a module of its `lib.rs` re-exported. A crate that has
    /// an `enums.rs` already is left as it is: said.
    fn enums(&self, domain: &str, dir: &Path, lib: &Path) -> Result {
        let mine: Vec<&zeste_db::migrations::EnumState> = self
            .inspected
            .state
            .enums
            .iter()
            .filter(|e| self.plan.objects.get(&e.name).map(String::as_str) == Some(domain))
            .collect();
        if mine.is_empty() {
            return Ok(());
        }
        let file = dir.join("src/enums.rs");
        if file.exists() {
            println!(
                "  NOT written {}: it exists; add {} by hand",
                file.display(),
                mine.iter()
                    .map(|e| e.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            return Ok(());
        }
        write_new(&file, &crate::inspect::enum_source::enums_source(&mine))?;
        extend_lib_with_enums(lib)
    }

    /// A new models crate's `lib.rs`, with the extensions and the objects
    /// its first migration creates (each object's SQL in `sql/`).
    fn lib(&self, domain: &str, dir: &Path, modules: &[(String, String)]) -> Result {
        let plan = self.plan;
        let mut objects = Vec::new();
        for object in &self.inspected.state.objects {
            if plan.objects.get(&object.name).map(String::as_str) == Some(domain) {
                let file = format!(
                    "{}.sql",
                    module_name(object.name.split('(').next().unwrap())
                );
                write_new(&dir.join("sql").join(&file), &format!("{}\n", object.sql))?;
                objects.push((object, file));
            }
        }
        let extensions: Vec<&String> = plan
            .extensions
            .iter()
            .filter(|(_, domains)| domains.iter().any(|d| d == domain))
            .map(|(name, _)| name)
            .collect();
        std::fs::write(
            dir.join("src/lib.rs"),
            lib_source(domain, modules, &extensions, &objects),
        )?;
        Ok(())
    }
}
