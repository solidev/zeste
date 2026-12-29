//! `zeste add model`: a model in a file of its own in its domain's models
//! crate (`src/book.rs` for `Book`), as `inspect` writes them; the crate's
//! `lib.rs` given its module, its re-export and its table in `schema()`;
//! jiff in the manifest when a type names it by its path. No migration:
//! `zeste make` writes it once the model is what it should be.
//!
//! - `source.rs`: the file's text, with the imports its fields need.

use std::path::{Path, PathBuf};

use super::{edit_rust, rust_files, shown, write_new};
use crate::Result;
use crate::edit;
use crate::names::{self, check_domain, check_model, ident};
use crate::project::Project;

mod source;

/// The `src/` of a domain's models crate, which must have a `lib.rs`.
fn models_src(project: &Project, domain: &str) -> Result<PathBuf> {
    let src = project.layer_dir(domain, "models").join("src");
    if !src.join("lib.rs").is_file() {
        return Err(format!(
            "the domain {domain} has no models crate (looked for {})",
            src.join("lib.rs").display()
        )
        .into());
    }
    Ok(src)
}

/// `zeste add model`.
pub(super) fn model(
    project: &Project,
    domain: &str,
    name: &str,
    fields: &[String],
    bare: bool,
) -> Result {
    check_domain(domain)?;
    check_model(name)?;
    let src = models_src(project, domain)?;
    let parsed = parse_fields(fields)?;
    let files = rust_files(&src);
    if let Some(file) = files.iter().find(|file| declares(file, name)) {
        return Err(format!("{} already has a struct {name}", file.display()).into());
    }
    let module = names::snake(name);
    let table = format!("{}_{module}", ident(domain));
    let siblings = source::crate_types(&files);
    let text = source::model_file(name, &table, &parsed, &siblings, bare);
    write_new(&src.join(format!("{module}.rs")), &text)?;
    // A type of jiff's by its path needs the crate.
    if parsed
        .iter()
        .any(|(_, ty)| edit::type_roots(ty).iter().any(|root| root == "jiff"))
    {
        jiff_dependency(&project.layer_dir(domain, "models").join("Cargo.toml"))?;
    }
    let item = format!("zeste::schema::Table::of::<{name}>()");
    edit_rust(
        &src.join("lib.rs"),
        &format!(
            "`mod {module};`, `pub use {module}::*;` and `{item},` in the `vec!` of `schema()`"
        ),
        |source| {
            let source = edit::module_insert(source, &module)?;
            edit::vec_insert(&source, "schema", &item)
        },
    )?;
    println!("No migration is written: `zeste make` writes it, once {name} is what it should be.");
    Ok(())
}

/// Does the file declare a struct `name`?
fn declares(file: &Path, name: &str) -> bool {
    std::fs::read_to_string(file).is_ok_and(|source| edit::struct_fields(&source, name).is_some())
}

/// The fields given as `name:RustType`, each checked: a field's name (not
/// `id`, which every model has) and a Rust type.
fn parse_fields(fields: &[String]) -> Result<Vec<(String, String)>> {
    let mut parsed = Vec::new();
    for field in fields {
        let (field, ty) = field
            .split_once(':')
            .ok_or_else(|| format!("`{field}`: a field is name:RustType, as `number:i32`"))?;
        if syn::parse_str::<syn::Ident>(field).is_err() || field == "id" {
            return Err(format!("`{field}` cannot be a field's name").into());
        }
        if syn::parse_str::<syn::Type>(ty).is_err() {
            return Err(format!("`{ty}` is not a Rust type").into());
        }
        parsed.push((field.to_owned(), ty.to_owned()));
    }
    Ok(parsed)
}

/// jiff as a dependency of the models crate, for a type that names it by
/// its path (`jiff::civil::Date`), if the crate has none.
fn jiff_dependency(manifest: &Path) -> Result {
    let mut document = edit::manifest(manifest)?;
    let dependencies = document["dependencies"]
        .as_table_mut()
        .ok_or("[dependencies] is not a table")?;
    if dependencies.contains_key("jiff") {
        return Ok(());
    }
    dependencies.insert(
        "jiff",
        toml_edit::Item::Value(
            "{ version = \"1\", features = [\"serde\"] }"
                .parse::<toml_edit::Value>()
                .map_err(|e| e.to_string())?,
        ),
    );
    std::fs::write(manifest, document.to_string())?;
    println!("  edited {} (jiff)", shown(manifest));
    Ok(())
}

#[cfg(test)]
mod tests;
