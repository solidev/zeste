//! `zeste add pages`: a page set of a model in its domain's pages crate,
//! a folder (`src/<module>/mod.rs` and its templates beside it,
//! `templates/fields.html` shared), mounted in `pages()`; the
//! model made serializable (an update form is filled from it), the
//! crate given the models crate.

use std::path::Path;

// ANCHOR: uses
use zeste_cli::add::resource::{model_fields, models_home};
use zeste_cli::add::{edit_rust, write_new};
use zeste_cli::edit;
use zeste_cli::names::{self, check_domain, check_model, ident, krate};
use zeste_cli::project::{Project, manifest_path, relative};
use zeste_cli::{Result, RuleArg};

use crate::templates;
// ANCHOR_END: uses

// ANCHOR: pages
/// `zeste add pages`.
pub fn pages(
    project: &Project,
    domain: &str,
    model: &str,
    rule: RuleArg,
    path: Option<&str>,
    models: Option<&str>,
    bare: bool,
) -> Result {
    check_domain(domain)?;
    check_model(model)?;
    let dir = project.layer_dir(domain, "pages");
    if !dir.join("Cargo.toml").is_file() {
        return Err(format!(
            "the domain {domain} has no pages crate: `zeste add layer {domain} pages` creates it"
        )
        .into());
    }
    let home = models_home(project, domain, model, models)?;
    let models_dir = project.layer_dir(&home, "models");
    let models_crate = ident(&krate(&home, "models"));
    let (fields, imports, excluded) = model_fields(&models_dir, &models_crate, model)?;
    let keys = key_targets(&fields, &imports, &models_dir, &models_crate);
    let module = names::plural(&names::snake(model));
    let set = templates::PageSet {
        model,
        models: &models_crate,
        module: &module,
        path: path.unwrap_or(&module),
        fields: &fields,
        excluded: &excluded,
        keys: &keys,
        rule,
        bare,
    };
    let file = dir.join("src").join(format!("{module}.rs"));
    if file.exists() {
        return Err(format!(
            "{} exists: the page set would be its folder",
            file.display()
        )
        .into());
    }
    let folder = dir.join("src").join(&module);
    write_new(&folder.join("mod.rs"), &set.module())?;
    for (file, text) in set.templates() {
        write_new(&folder.join(file), &text)?;
    }
    let macros = dir.join("templates/fields.html");
    if !macros.exists() {
        write_new(&macros, templates::FIELDS_HTML)?;
    }
    mount(&dir.join("src/lib.rs"), &module, model)?;
    let manifest = dir.join("Cargo.toml");
    let models_path = manifest_path(&relative(&dir, &models_dir));
    if edit::add_path_dependency(&manifest, &krate(&home, "models"), &models_path)? {
        println!("  edited {}", zeste_cli::add::shown(&manifest));
    }
    serializable(&models_dir, model)
}
// ANCHOR_END: pages

/// The models the model's keys name (`author_id: AuthorId` names
/// `Author`): in its own crate, with the field an option shows (`name`,
/// `title`, `label`, `code`, a text); in another, by the key's import,
/// shown by its key.
fn key_targets(
    fields: &[(String, String)],
    imports: &[String],
    models_dir: &Path,
    models_crate: &str,
) -> Vec<templates::KeyTarget> {
    let mut out: Vec<templates::KeyTarget> = Vec::new();
    for (name, ty) in fields {
        let bare = ty.trim_start_matches("Option<").trim_end_matches('>');
        let (Some(_), Some(target)) = (name.strip_suffix("_id"), bare.strip_suffix("Id")) else {
            continue;
        };
        if target.is_empty() || out.iter().any(|t| t.model == target) {
            continue;
        }
        let found = match model_fields(models_dir, models_crate, target) {
            Ok((fields, _, _)) => Some((format!("{models_crate}::{target}"), label_of(&fields))),
            Err(_) => imports
                .iter()
                .find_map(|i| i.strip_suffix(&format!("::{bare}")))
                .map(|module| (format!("{module}::{target}"), None)),
        };
        if let Some((path, label)) = found {
            out.push(templates::KeyTarget {
                model: target.to_owned(),
                path,
                label,
            });
        }
    }
    out
}

/// The field an option of a key shows: the first text named as a label
/// is (`name`, `title`, `label`, `code`).
fn label_of(fields: &[(String, String)]) -> Option<String> {
    ["name", "title", "label", "code"]
        .into_iter()
        .find_map(|wanted| {
            fields
                .iter()
                .find(|(name, ty)| name == wanted && ty == "String")
                .map(|(name, _)| name.clone())
        })
}

// ANCHOR: mount
/// The set's module and its line in the chain of `pages()`.
fn mount(lib: &Path, module: &str, model: &str) -> Result {
    edit_rust(lib, &format!("`pub mod {module};`"), |source| {
        edit::mod_insert(source, module)
    })?;
    let line = format!(".set::<{module}::{model}Pages>()");
    edit_rust(
        lib,
        &format!("`{line}` in the chain of `pages()`"),
        |source| edit::chain_insert(source, "pages", &line, &["set"]),
    )
}
// ANCHOR_END: mount

/// The model derives `serde::Serialize` (its update form is filled from
/// it), and its crate has serde.
fn serializable(models_dir: &Path, model: &str) -> Result {
    for file in zeste_cli::add::rust_files(&models_dir.join("src")) {
        let source = std::fs::read_to_string(&file)?;
        if !edit::has_model(&source, model) {
            continue;
        }
        edit_rust(&file, &format!("`serde::Serialize` on {model}"), |source| {
            edit::add_derive(source, model, "serde::Serialize")
        })?;
        let manifest = models_dir.join("Cargo.toml");
        if edit::add_workspace_dependency(&manifest, "serde")? {
            println!("  edited {}", zeste_cli::add::shown(&manifest));
        }
        return Ok(());
    }
    Ok(())
}
