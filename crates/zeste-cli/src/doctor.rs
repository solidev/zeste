//! `zeste doctor`: the rules between crates that the compiler does not
//! enforce, read from `cargo metadata` without building anything.

use std::collections::BTreeSet;
use std::process::ExitCode;

use serde_json::Value;

use crate::Result;
use crate::edit;
use crate::names::{ident, layer_rank};
use crate::project::Project;

/// `zeste doctor`: every rule checked, every problem said, the exit
/// status a failure when there is one.
pub fn run() -> Result<ExitCode> {
    let project = Project::find()?;
    let metadata = project.metadata(true)?;
    let packages = domain_packages(&metadata, &project);
    let mut problems = Vec::new();
    for package in &packages {
        problems.extend(crate_problems(package));
    }
    problems.extend(mount_problems(&project, &packages)?);
    problems.extend(version_problem(&metadata));
    Ok(report(&problems))
}

/// The workspace's packages that are the domains' crates: those under the
/// folder of the domains.
fn domain_packages<'a>(metadata: &'a Value, project: &Project) -> Vec<&'a Value> {
    let members: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|package| {
            package["id"]
                .as_str()
                .is_some_and(|id| members.contains(id))
        })
        .filter(|package| {
            package["manifest_path"]
                .as_str()
                .is_some_and(|path| std::path::Path::new(path).starts_with(&project.crates))
        })
        .collect()
}

/// A domain's crate: what it depends on, and, for a models crate, its
/// index of migrations and the models its `schema()` lists.
fn crate_problems(package: &Value) -> Vec<String> {
    let name = package["name"].as_str().unwrap_or_default();
    let Some((_, layer)) = split(name) else {
        return Vec::new();
    };
    let mut problems = dependency_problems(package, name, layer);
    if layer == "models" {
        let manifest = package["manifest_path"].as_str().unwrap_or_default();
        let dir = std::path::Path::new(manifest).parent().unwrap();
        if !dir.join("migrations/embedded.rs").is_file() {
            problems.push(format!(
                "{name} has no migrations/embedded.rs: it does not compile without it \
                 (`zeste check` writes it)"
            ));
        }
        problems.extend(unlisted_models(name, &dir.join("src")));
    }
    problems
}

/// `word` after its article: "a models", "an api", "an ops".
fn a(word: &str) -> String {
    match word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        true => format!("an {word}"),
        false => format!("a {word}"),
    }
}

/// A crate's dependencies (not its dev-dependencies) on the domains'
/// crates: an api crate on another, a layer on one above it.
fn dependency_problems(package: &Value, name: &str, layer: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for dependency in package["dependencies"].as_array().into_iter().flatten() {
        if dependency["kind"]
            .as_str()
            .is_some_and(|kind| kind == "dev")
        {
            continue;
        }
        let other = dependency["name"].as_str().unwrap_or_default();
        let Some((_, other_layer)) = split(other) else {
            continue;
        };
        if layer == "api" && other_layer == "api" {
            problems.push(format!(
                "{name} depends on {other}: an api crate never depends on another \
                 (the book, Crates); what both need goes in a shared crate"
            ));
        } else if layer_rank(other_layer) > layer_rank(layer) {
            problems.push(format!(
                "{name} depends on {other}: {} crate does not depend on {} \
                 crate (the book, Crates)",
                a(layer),
                a(other_layer)
            ));
        }
    }
    problems
}

/// The domain and the layer of a crate named `<domain>-<layer>`.
fn split(name: &str) -> Option<(&str, &str)> {
    let (domain, layer) = name.rsplit_once('-')?;
    layer_rank(layer).map(|_| (domain, layer))
}

/// The models of a crate that its `schema()` does not list: they would
/// have no table, and no migration. And those of another crate's table
/// (`elsewhere`) that its domain is not given: nothing would compare them.
fn unlisted_models(name: &str, src: &std::path::Path) -> Vec<String> {
    let lib = std::fs::read_to_string(src.join("lib.rs")).unwrap_or_default();
    let Some(listed) = edit::schema_models(&lib) else {
        return Vec::new();
    };
    let given = edit::elsewhere_given(&lib);
    let sources = sources(src);
    let models = |find: fn(&str) -> Vec<String>, known: &[String]| -> Vec<String> {
        let mut models: Vec<String> = sources.iter().flat_map(|text| find(text)).collect();
        models.retain(|model| !known.contains(model));
        models.sort();
        models
    };
    let without_table = models(edit::models, &listed).into_iter().map(|model| {
        format!(
            "{name}: `{model}` derives Model and is not in schema(): it has no table \
             (`zeste::schema::Table::of::<{model}>()`)"
        )
    });
    let not_compared = models(edit::elsewhere_models, &given)
        .into_iter()
        .map(|model| {
            format!(
                "{name}: `{model}` is another crate's table and is not given to the domain: \
                 `zeste check` does not compare it (`domain!(..).elsewhere::<{model}>()`)"
            )
        });
    without_table.chain(not_compared).collect()
}

/// The text of every Rust file below a folder.
fn sources(src: &std::path::Path) -> Vec<String> {
    let mut files = vec![src.to_path_buf()];
    let mut out = Vec::new();
    while let Some(path) = files.pop() {
        if path.is_dir() {
            let entries = std::fs::read_dir(&path).into_iter().flatten().flatten();
            files.extend(entries.map(|e| e.path()));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.extend(std::fs::read_to_string(&path));
        }
    }
    out
}

/// What `app()` does not mount: a models crate not given (its tables never
/// migrated), an api crate not mounted. When `app()` is not a chain the
/// tool reads, it says so and checks nothing.
fn mount_problems(project: &Project, packages: &[&Value]) -> Result<Vec<String>> {
    let app_lib = project.app_dir()?.join("src/lib.rs");
    let source = std::fs::read_to_string(&app_lib).unwrap_or_default();
    let mounted = |method: &str| -> Option<BTreeSet<String>> {
        edit::chain_args(&source, "app", method).ok().map(|args| {
            args.iter()
                .filter_map(|arg| arg.split("::").next().map(str::to_owned))
                .collect()
        })
    };
    let (Some(models), Some(apis)) = (mounted("models"), mounted("api")) else {
        println!(
            "{}: app() is not a chain the tool reads; what it mounts is not checked",
            app_lib.display()
        );
        return Ok(Vec::new());
    };
    let mut problems = Vec::new();
    for package in packages {
        // Out on purpose, said by its manifest.
        if package["metadata"]["zeste"]["mounted"] == false {
            continue;
        }
        let name = package["name"].as_str().unwrap_or_default();
        match split(name) {
            Some((_, "models")) if !models.contains(&ident(name)) => problems.push(format!(
                "{name} is not in app(): its tables are never migrated \
                 (`.models({}::migrations())`; out on purpose, `mounted = false` in its \
                 manifest's [package.metadata.zeste])",
                ident(name)
            )),
            Some((_, "api")) if !apis.contains(&ident(name)) => problems.push(format!(
                "{name} is not mounted by app() (`.api({}::api())`)",
                ident(name)
            )),
            _ => {}
        }
    }
    Ok(problems)
}

/// The application's zeste, when it is not the tool's version.
fn version_problem(metadata: &Value) -> Option<String> {
    let tool = env!("CARGO_PKG_VERSION");
    let zeste = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|package| package["name"] == "zeste")?;
    let version = zeste["version"].as_str().unwrap_or_default();
    (version != tool)
        .then(|| format!("the application uses zeste {version}, this tool is of zeste {tool}"))
}

/// The problems printed, with their count; a failure when there is one.
fn report(problems: &[String]) -> ExitCode {
    for problem in problems {
        println!("{problem}");
    }
    if problems.is_empty() {
        println!("Nothing to report.");
        return ExitCode::SUCCESS;
    }
    match problems.len() {
        1 => println!("1 problem."),
        n => println!("{n} problems."),
    }
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests;
