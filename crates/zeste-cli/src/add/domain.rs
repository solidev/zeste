//! `zeste add domain` and `zeste add layer`: a layer's crate written (its
//! manifest, its `lib.rs`, a models crate's empty index of migrations),
//! the layers below it as its dependencies, it as a dependency of those
//! above, and, for models and api, its line in `app()` (`mount`). Also
//! called by `zeste new --domain` and by `inspect`, for the crates it
//! creates.

use super::{edit_rust, shown, write_new};
use crate::Result;
use crate::edit;
use crate::names::{LAYERS, check_domain, krate, layer_rank};
use crate::project::{Project, manifest_path, relative};
use crate::templates;

/// `--layers` as layers, from the bottom, each once: `models` always
/// among them, since every other layer depends on it.
fn parse_layers(layers: &[String]) -> Result<Vec<&'static str>> {
    let mut out: Vec<&'static str> = Vec::new();
    for layer in layers {
        let rank = layer_rank(layer).ok_or_else(|| {
            format!(
                "`{layer}` is not a layer: {} (from the bottom)",
                LAYERS.join(", ")
            )
        })?;
        out.push(LAYERS[rank]);
    }
    if !out.contains(&"models") {
        out.insert(0, "models");
    }
    out.sort_by_key(|layer| layer_rank(layer));
    out.dedup();
    Ok(out)
}

/// `zeste add domain`.
pub fn domain(project: &Project, name: &str, layers: &[String]) -> Result {
    check_domain(name)?;
    let layers = parse_layers(layers)?;
    if !project.layers(name).is_empty() {
        return Err(format!(
            "the domain {name} exists; `zeste add layer {name} <layer>` adds a layer to it"
        )
        .into());
    }
    println!("domain {name}");
    for layer in layers {
        self::layer(project, name, layer)?;
    }
    Ok(())
}

/// `zeste add layer`: the crate, the layers below it as its dependencies,
/// and it as a dependency of the layers above it; in `app()` for models and
/// api.
pub fn layer(project: &Project, domain: &str, layer: &str) -> Result {
    write_layer(project, domain, layer)?;
    if let Some(line) = templates::app_line(domain, layer) {
        mount(project, domain, layer, &line)?;
    }
    Ok(())
}

/// A layer that `app()` is not given, said in its manifest: `doctor` does
/// not ask for it. For the models of a database the application does not
/// migrate.
pub fn unmounted_layer(project: &Project, domain: &str, layer: &str) -> Result {
    write_layer(project, domain, layer)?;
    let manifest = project.layer_dir(domain, layer).join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?;
    std::fs::write(&manifest, text + templates::UNMOUNTED)?;
    Ok(())
}

/// The crate of a layer, its dependencies and those of the layers above.
fn write_layer(project: &Project, domain: &str, layer: &str) -> Result {
    check_domain(domain)?;
    let rank = layer_rank(layer)
        .ok_or_else(|| format!("`{layer}` is not a layer: {}", LAYERS.join(", ")))?;
    let existing = project.layers(domain);
    if existing.contains(&layer) {
        return Err(format!("{} exists", krate(domain, layer)).into());
    }
    if layer != "models" && !existing.contains(&"models") {
        return Err(format!(
            "the domain {domain} has no models crate: `zeste add domain {domain}` creates it"
        )
        .into());
    }
    let dir = project.layer_dir(domain, layer);
    let below: Vec<(String, String)> = existing
        .iter()
        .filter(|other| layer_rank(other) < Some(rank))
        .map(|other| {
            let path = relative(&dir, &project.layer_dir(domain, other));
            (krate(domain, other), manifest_path(&path))
        })
        .collect();
    write_new(
        &dir.join("Cargo.toml"),
        &templates::layer_manifest(domain, layer, &below),
    )?;
    for name in templates::shared_dependencies(layer) {
        if edit::share_dependency(&project.root.join("Cargo.toml"), name)? {
            println!("  edited Cargo.toml ({name})");
        }
    }
    write_new(
        &dir.join("src/lib.rs"),
        &templates::layer_lib(domain, layer),
    )?;
    if layer == "models" {
        write_new(
            &dir.join("migrations").join("embedded.rs"),
            templates::EMPTY_INDEX,
        )?;
    }
    if layer == "pages" {
        write_new(
            &dir.join("templates").join("base.html"),
            templates::BASE_HTML,
        )?;
    }
    depend_above(project, domain, layer, &existing)
}

/// The layers of the domain above `layer` depend on it.
fn depend_above(project: &Project, domain: &str, layer: &str, existing: &[&str]) -> Result {
    let dir = project.layer_dir(domain, layer);
    for other in existing
        .iter()
        .filter(|other| layer_rank(other) > layer_rank(layer))
    {
        let other_dir = project.layer_dir(domain, other);
        let path = manifest_path(&relative(&other_dir, &dir));
        if edit::add_path_dependency(&other_dir.join("Cargo.toml"), &krate(domain, layer), &path)? {
            println!("  edited {}", shown(&other_dir.join("Cargo.toml")));
        }
    }
    Ok(())
}

/// The application depends on a crate and has its line in `app()`.
fn mount(project: &Project, domain: &str, layer: &str, line: &str) -> Result {
    let app_dir = project.app_dir()?;
    let path = manifest_path(&relative(&app_dir, &project.layer_dir(domain, layer)));
    let manifest = app_dir.join("Cargo.toml");
    if edit::add_path_dependency(&manifest, &krate(domain, layer), &path)? {
        println!("  edited {}", shown(&manifest));
    }
    let lib = app_dir.join("src/lib.rs");
    if layer == "pages" {
        return mount_site(&lib, line);
    }
    let after: &[&str] = match layer {
        "models" => &["models"],
        _ => &["api", "models"],
    };
    edit_rust(
        &lib,
        &format!("`{line}` in the chain of `app()`"),
        |source| edit::chain_insert(source, "app", line, after),
    )
}

/// A pages crate in the application's site: `site()` (written the first
/// time, given to `app()` with `.with(site())`) merges each domain's
/// pages, one site, one plugin.
fn mount_site(lib: &std::path::Path, line: &str) -> Result {
    let source = std::fs::read_to_string(lib)?;
    if !source.contains("fn site()") {
        edit_rust(lib, "`fn site()`", |source| {
            edit::insert_before_fn(source, "site", templates::SITE_FN)
        })?;
        edit_rust(lib, "`.with(site())` in the chain of `app()`", |source| {
            edit::chain_insert(source, "app", ".with(site())", &["with", "api", "models"])
        })?;
    }
    edit_rust(
        lib,
        &format!("`{line}` in the chain of `site()`"),
        |source| edit::chain_insert(source, "site", line, &["merge"]),
    )
}
