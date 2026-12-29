//! `zeste add resource`: a resource's folder (serializers, filters, views)
//! written from the model's fields as its source declares them, mounted in
//! `api()`; the api crate given the models crate and what the fields'
//! types come from. Said when the rule keeps everyone out because the
//! application signs nobody in.

use std::path::Path;

use super::{edit_rust, rust_files, shown, write_new};
use crate::edit;
use crate::names::{self, check_domain, check_model, ident, krate};
use crate::project::{Project, manifest_path, relative};
use crate::templates;
use crate::{Result, RuleArg};

/// The domain whose models crate has `model`.
fn find_model(project: &Project, model: &str) -> Vec<String> {
    project
        .domains()
        .into_iter()
        .filter(|domain| {
            let src = project.layer_dir(domain, "models").join("src");
            rust_files(&src).iter().any(|file| {
                std::fs::read_to_string(file).is_ok_and(|source| edit::has_model(&source, model))
            })
        })
        .collect()
}

/// `zeste add resource`.
pub(super) fn resource(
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
    let api_dir = project.layer_dir(domain, "api");
    if !api_dir.join("Cargo.toml").is_file() {
        return Err(format!(
            "the domain {domain} has no api crate: `zeste add layer {domain} api` creates it"
        )
        .into());
    }
    let home = models_home(project, domain, model, models)?;
    let models_dir = project.layer_dir(&home, "models");
    let models_crate = ident(&krate(&home, "models"));
    let (fields, imports, excluded) = model_fields(&models_dir, &models_crate, model)?;
    let module = names::plural(&names::snake(model));
    let path = path.unwrap_or(&module).to_owned();
    let template = templates::Resource {
        model,
        models: &models_crate,
        module: &module,
        path: &path,
        excluded: &excluded,
        rule,
        bare,
    };
    write_folder(&api_dir, &template)?;
    mount(&api_dir.join("src/lib.rs"), &module, model)?;
    dependencies(&api_dir, &home, &models_dir, &imports, &fields)?;
    if matches!(rule, RuleArg::Staff | RuleArg::Superuser) && !signs_in(project) {
        println!(
            "\n{}/views.rs: #[rule({})], and this application signs nobody in.\n\
             Nobody can reach /{path} until it does (the book, \"Authentication\"),\n\
             or until the rule is another: --rule anyone",
            module,
            rule.name()
        );
    }
    Ok(())
}

/// The domain whose models crate has the model: `--models`, or the one
/// domain that has it (none, or several, is refused).
pub fn models_home(
    project: &Project,
    domain: &str,
    model: &str,
    models: Option<&str>,
) -> Result<String> {
    if let Some(models) = models {
        return Ok(models.to_owned());
    }
    match find_model(project, model).as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!(
            "no models crate has a model {model}: `zeste add model {domain} {model} …` writes it"
        )
        .into()),
        several => Err(format!(
            "{model} is a model of {}: say which with --models <domain>",
            several.join(" and ")
        )
        .into()),
    }
}

/// The resource's folder, written whole: refused if it exists.
fn write_folder(api_dir: &Path, template: &templates::Resource) -> Result {
    let dir = api_dir.join("src").join(template.module);
    if dir.exists() {
        return Err(format!("{} exists", dir.display()).into());
    }
    write_new(&dir.join("mod.rs"), &template.module())?;
    write_new(&dir.join("serializers.rs"), &template.serializers())?;
    write_new(&dir.join("filters.rs"), &template.filters())?;
    write_new(&dir.join("views.rs"), &template.views())
}

/// The resource's module and its line in the chain of `api()`, in the api
/// crate's `lib.rs`.
fn mount(lib: &Path, module: &str, model: &str) -> Result {
    edit_rust(lib, &format!("`pub mod {module};`"), |source| {
        edit::mod_insert(source, module)
    })?;
    let line = format!(".resource::<{module}::{model}Resource>()");
    edit_rust(
        lib,
        &format!("`{line}` in the chain of `api()`"),
        |source| edit::chain_insert(source, "api", &line, &["resource"]),
    )
}

/// The api crate needs the models crate, and what the fields' types come
/// from: `use jiff::civil::Date` brought along, or `jiff::civil::Date`
/// written in a type, the crate it names, as the models crate has it.
fn dependencies(
    api_dir: &Path,
    home: &str,
    models_dir: &Path,
    imports: &[String],
    fields: &[(String, String)],
) -> Result {
    let manifest = api_dir.join("Cargo.toml");
    let models_path = manifest_path(&relative(api_dir, models_dir));
    if edit::add_path_dependency(&manifest, &krate(home, "models"), &models_path)? {
        println!("  edited {}", shown(&manifest));
    }
    let mut roots: Vec<String> = imports
        .iter()
        .filter_map(|import| import.split("::").next().map(str::to_owned))
        .collect();
    for (_, ty) in fields {
        roots.extend(edit::type_roots(ty));
    }
    roots.sort();
    roots.dedup();
    for root in roots
        .iter()
        .filter(|root| !matches!(root.as_str(), "std" | "core" | "zeste"))
    {
        if edit::copy_dependency(&manifest, root, &models_dir.join("Cargo.toml"))? {
            println!("  edited {} ({root})", shown(&manifest));
        }
    }
    Ok(())
}

/// A model's fields (name, type as written), the `use` lines they need
/// (the api crate's dependencies), and the columns its behaviours write.
type Fields = (Vec<(String, String)>, Vec<String>, Vec<String>);

/// What the resource takes of a model, from the file of the models crate
/// that declares it.
pub fn model_fields(models_dir: &Path, models_crate: &str, model: &str) -> Result<Fields> {
    for file in rust_files(&models_dir.join("src")) {
        let source = std::fs::read_to_string(&file)?;
        if !edit::has_model(&source, model) {
            continue;
        }
        let fields = edit::struct_fields(&source, model).unwrap_or_default();
        let imports = field_imports(&source, model, models_crate, &fields);
        let excluded = edit::behaviour_columns(&source, model);
        return Ok((fields, imports, excluded));
    }
    Err(format!("{model} is not found in {}", models_dir.display()).into())
}

/// The paths of the names the fields' types use: the file's imports (a
/// `crate::` named from outside), the types declared beside the model (an
/// enum of choices), the key aliases the derive makes beside each model
/// (`BookId`), these two from the models crate, as the model is.
fn field_imports(
    source: &str,
    model: &str,
    models_crate: &str,
    fields: &[(String, String)],
) -> Vec<String> {
    let named = |name: &str| {
        fields.iter().any(|(_, ty)| {
            ty.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == name)
        })
    };
    let mut imports: Vec<String> = edit::imports(source)
        .into_iter()
        .filter(|(name, _)| named(name))
        .map(|(_, path)| from_outside(&path, models_crate))
        .collect();
    imports.extend(
        edit::declared_types(source)
            .into_iter()
            .filter(|name| name != model && named(name))
            .map(|name| format!("{models_crate}::{name}")),
    );
    imports.extend(
        edit::declared_types(source)
            .into_iter()
            .filter(|name| edit::has_model(source, name))
            .map(|name| format!("{name}Id"))
            .filter(|alias| named(alias))
            .map(|alias| format!("{models_crate}::{alias}")),
    );
    imports
}

/// A path of the models crate's, as another crate writes it: `crate::`
/// (a model's file importing its sibling's key) becomes the crate's name.
fn from_outside(path: &str, models_crate: &str) -> String {
    match path.strip_prefix("crate::") {
        Some(rest) => format!("{models_crate}::{rest}"),
        None => path.to_owned(),
    }
}

/// Whether `app()` signs users in: `.auth(…)`, or the `zeste-auth`
/// plugin.
fn signs_in(project: &Project) -> bool {
    let Ok(dir) = project.app_dir() else {
        return true;
    };
    std::fs::read_to_string(dir.join("src/lib.rs")).is_ok_and(|source| {
        source.contains("zeste_auth::Auth")
            || edit::chain_args(&source, "app", "auth")
                .map_or(source.contains(".auth("), |args| !args.is_empty())
    })
}

#[cfg(test)]
mod tests;
