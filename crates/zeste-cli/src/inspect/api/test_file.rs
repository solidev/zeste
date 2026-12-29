//! The application's `tests/api.rs`: each resource listed from the source
//! database, then each row created, changed and deleted through the API in
//! a schema migrated from nothing; with the dependencies it needs. A second
//! apply adds its new resources to `RESOURCES`.

use std::fmt::Write as _;

use super::Written;
use crate::Result;
use crate::add::write_new;
use crate::project::Project;

/// A test of the application's API, on the database the models were
/// written from (only read) and a schema migrated from nothing.
pub(super) fn write_test(project: &Project, written: &[Written]) -> Result {
    write_new(
        &project.app_dir()?.join("tests/api.rs"),
        &test_source(written),
    )?;
    test_dependencies(project)
}

/// The test written before, given the new resources: their lines at the end
/// of `RESOURCES`.
pub(super) fn extend_test(path: &std::path::Path, written: &[Written]) -> Result {
    let source = std::fs::read_to_string(path)?;
    let lines = resource_lines(written);
    let start = source.find("const RESOURCES: ");
    let end = start.and_then(|start| source[start..].find("\n];\n").map(|i| start + i + 1));
    match end {
        Some(at) => {
            let mut out = source.clone();
            out.insert_str(at, &lines);
            std::fs::write(path, out)?;
            println!("  edited {}", path.display());
        }
        None => println!(
            "  NOT edited {}: it is not as inspect wrote it; add to RESOURCES by hand:\n{lines}",
            path.display()
        ),
    }
    Ok(())
}

/// The lines of `RESOURCES`: `(path, key, the database gives the key,
/// &[generated columns])`.
fn resource_lines(written: &[Written]) -> String {
    let mut text = String::new();
    for resource in written {
        let generated: Vec<String> = resource
            .generated
            .iter()
            .map(|g| format!("{g:?}"))
            .collect();
        let _ = writeln!(
            text,
            "    ({:?}, {:?}, {}, &[{}]),",
            resource.path,
            resource.key,
            resource.identity,
            generated.join(", ")
        );
    }
    text
}

/// The test, its resources listed between its head and its end.
fn test_source(written: &[Written]) -> String {
    let mut text = String::from(TEST_HEAD);
    text.push_str("const RESOURCES: &[(&str, &str, bool, &[&str])] = &[\n");
    text.push_str(&resource_lines(written));
    text.push_str("];\n");
    text.push_str(TEST_BODY);
    text
}

/// The application's dev-dependencies the test needs: axum, tower,
/// http-body-util, serde_json; those it has are left as they are.
fn test_dependencies(project: &Project) -> Result {
    let manifest = project.app_dir()?.join("Cargo.toml");
    let mut document: toml_edit::DocumentMut = std::fs::read_to_string(&manifest)?.parse()?;
    if document.get("dev-dependencies").is_none() {
        document["dev-dependencies"] = toml_edit::table();
    }
    let dev = document["dev-dependencies"]
        .as_table_mut()
        .ok_or("[dev-dependencies] is not a table")?;
    for (name, spec) in [
        ("axum", "\"0.8\""),
        ("tower", "{ version = \"0.5\", features = [\"util\"] }"),
        ("http-body-util", "\"0.1\""),
        ("serde_json", "\"1\""),
    ] {
        if !dev.contains_key(name) {
            dev.insert(
                name,
                toml_edit::Item::Value(
                    spec.parse::<toml_edit::Value>()
                        .map_err(|e| e.to_string())?,
                ),
            );
        }
    }
    std::fs::write(&manifest, document.to_string())?;
    Ok(())
}

/// The test before its `RESOURCES`: its doc, a sign-in for a superuser,
/// the request it makes.
const TEST_HEAD: &str = include_str!("../../../templates/inspect/api-test.rs");

/// The test after its `RESOURCES`: each resource listed, each row
/// created, changed and deleted.
const TEST_BODY: &str = include_str!("../../../templates/inspect/api-test-end.rs");
