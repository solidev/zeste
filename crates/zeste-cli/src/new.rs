//! `zeste new`: a workspace that builds, passes `check`, and serves an
//! empty API.

use std::path::{Path, PathBuf};

use crate::add::{self, write_new};
use crate::names::{check_domain, title};
use crate::project::{Project, manifest_path};
use crate::templates;
use crate::{NewArgs, Result, ServeWith};

/// The version a new project depends on: this tool's, since zeste's crates
/// are published together.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The workspace's line for zeste: the published crate of the tool's own
/// version; or by git (`--zeste-git`), or by path, to the `zeste` crate of
/// the checkout `--zeste` names, which must exist.
fn zeste_dependency(args: &NewArgs) -> Result<String> {
    if let Some(url) = &args.zeste_git {
        return Ok(format!("zeste = {{ git = {url:?} }}"));
    }
    let Some(checkout) = &args.zeste else {
        return Ok(format!("zeste = {VERSION:?}"));
    };
    let krate = checkout.join("crates").join("zeste");
    if !krate.join("Cargo.toml").is_file() {
        return Err(format!(
            "no zeste checkout at {}: --zeste takes the folder of zeste's workspace",
            checkout.display()
        )
        .into());
    }
    let krate = krate.canonicalize()?;
    Ok(format!("zeste = {{ path = {:?} }}", manifest_path(&krate)))
}

/// `zeste new`: the folder checked (new or empty, a name), the workspace
/// and the application written, the domains of `--domain` added; then the
/// next commands to run.
pub fn run(args: &NewArgs) -> Result {
    let root = absolute(&args.path)?;
    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("the project needs a folder name")?
        .to_owned();
    for domain in &args.domains {
        check_domain(domain)?;
    }
    if root.exists() && std::fs::read_dir(&root)?.next().is_some() {
        return Err(format!("{} exists and is not empty", root.display()).into());
    }
    let zeste = zeste_dependency(args)?;
    let title = args.title.clone().unwrap_or_else(|| title(&name));
    let user = name
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '_',
        })
        .collect::<String>();
    println!("project {name}");
    write_workspace(&root, &zeste, &title, &user)?;
    write_app(&root.join("app"), args, &title)?;
    std::fs::create_dir_all(root.join("crates"))?;
    let project = Project {
        root: root.clone(),
        app: "app".to_owned(),
        crates: root.join("crates"),
    };
    for domain in &args.domains {
        add::domain(&project, domain, &["models".to_owned(), "api".to_owned()])?;
    }
    println!(
        "\nNext:\n  cd {}\n  docker compose up -d\n  zeste check\n  zeste migrate\n  zeste serve",
        args.path.display()
    );
    Ok(())
}

/// The workspace's own files: its manifest (zeste and its version), the
/// database of `docker compose` and the `.env` that points to it (its user
/// named after the project), `.gitignore`, `README.md`.
fn write_workspace(root: &Path, zeste: &str, title: &str, user: &str) -> Result {
    write_new(&root.join("Cargo.toml"), &templates::workspace(zeste))?;
    write_new(
        &root.join("docker-compose.yml"),
        &templates::docker_compose(user),
    )?;
    write_new(&root.join(".env.example"), &templates::env(user))?;
    write_new(&root.join(".env"), &templates::env(user))?;
    write_new(&root.join(".gitignore"), templates::GITIGNORE)?;
    write_new(&root.join("README.md"), &templates::readme(title))
}

/// The application's crate: its manifest (the web framework's feature),
/// `app()`, the binary (with its own server for `--serve own`), the test
/// of what `check` checks.
fn write_app(app: &Path, args: &NewArgs, title: &str) -> Result {
    write_new(
        &app.join("Cargo.toml"),
        &templates::app_manifest(args.web, args.serve),
    )?;
    write_new(&app.join("src/lib.rs"), &templates::app_lib(title))?;
    write_new(&app.join("src/main.rs"), &templates::app_main(args.serve))?;
    if args.serve == ServeWith::Own {
        write_new(&app.join("src/serve.rs"), &templates::app_serve(args.web))?;
    }
    write_new(&app.join("tests/schema.rs"), templates::APP_TEST)
}

/// A path from the current folder, when it is not absolute.
fn absolute(path: &Path) -> Result<PathBuf> {
    Ok(match path.is_absolute() {
        true => path.to_owned(),
        false => std::env::current_dir()?.join(path),
    })
}

#[cfg(test)]
mod tests;
