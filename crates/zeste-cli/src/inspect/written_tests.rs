//! The application's tests an apply writes: `tests/read.rs` reads rows of
//! every table through its model, `tests/copy.rs` copies them into a schema
//! migrated from nothing and reads them back. The models of another
//! database are only read, by a `tests/read.rs` of their crate. A second apply adds the new
//! models' lines to the tests written before.

use std::fmt::Write as _;
use std::path::Path;

use zeste_db::inspect::Inspected;

use super::databases::{DEFAULT, source_variable};
use super::names::field;
use crate::Result;
use crate::add::write_new;
use crate::project::Project;

/// A test of the package in `dir` (the application; the models' crate,
/// for another database) that reads rows of every table through its model,
/// from `ZESTE_INSPECT_SOURCE`: what a comparison of types cannot show.
pub(super) fn write_read_test(
    dir: &Path,
    database: &str,
    models: &[(String, String, String)],
) -> Result {
    let mut text = String::from(include_str!("../../templates/inspect/read-test.rs"));
    if database != DEFAULT {
        // Its models are of that database, which is another application's.
        text = text
            .replace("ZESTE_INSPECT_SOURCE", &source_variable(database))
            .replace(
                "Db::connect(&url).expect(\"database\")",
                &format!("Db::connect(&url).expect(\"database\").named({database:?}).read_only()"),
            );
    }
    let mut lines = String::new();
    for (krate, model, _) in models {
        let _ = writeln!(
            lines,
            "    rows += read::<{krate}::{model}>(&db, &mut failures).await;"
        );
    }
    let path = dir.join("tests/read.rs");
    if path.is_file() {
        // A project that has its test: the new models' lines after the others.
        return extend_test(&path, &lines, models.len(), |source, lines| {
            let at = source.rfind("    rows += read::<")?;
            let end = at + source[at..].find('\n')? + 1;
            let mut out = source.to_owned();
            out.insert_str(end, lines);
            Some(out)
        });
    }
    text.push_str(&lines);
    let _ = write!(
        text,
        include_str!("../../templates/inspect/read-test-end.rs"),
        tables = models.len()
    );
    write_new(&path, &text)?;
    // The test needs tokio.
    let manifest = dir.join("Cargo.toml");
    let mut document: toml_edit::DocumentMut = std::fs::read_to_string(&manifest)?.parse()?;
    if document.get("dev-dependencies").is_none() {
        document["dev-dependencies"] = toml_edit::table();
    }
    let dev = document["dev-dependencies"]
        .as_table_mut()
        .ok_or("[dev-dependencies] is not a table")?;
    if !dev.contains_key("tokio") {
        dev.insert(
            "tokio",
            toml_edit::Item::Value(
                "{ version = \"1\", features = [\"macros\", \"rt-multi-thread\"] }"
                    .parse::<toml_edit::Value>()
                    .map_err(|e| e.to_string())?,
            ),
        );
    }
    std::fs::write(&manifest, document.to_string())?;
    Ok(())
}

/// A test of the application that copies rows of every table from
/// `ZESTE_INSPECT_SOURCE` into a schema of `ZESTE_INSPECT_REBUILD` migrated
/// from nothing, through the models (`Insert`), and reads them back: that
/// every value as stored is written back the same.
pub(super) fn write_copy_test(
    project: &Project,
    inspected: &Inspected,
    models: &[(String, String, String)],
) -> Result {
    let app = project.app_dir()?;
    let mut text = String::from(include_str!("../../templates/inspect/copy-test.rs"));
    let mut lines = String::new();
    for (krate, model, table) in models {
        let Some(state) = inspected.state.table(table) else {
            continue;
        };
        let path = format!("{krate}::{model}");
        let _ = writeln!(
            lines,
            "    rows += copy::<{path}, _>(&from, &to, |r| {{\n        Insert::<{path}>::new()"
        );
        for column in state.columns.iter().filter(|c| c.generated.is_none()) {
            let field = field(&column.name)?;
            let method = match field.strip_prefix("r#") {
                Some(word) => format!("{word}_"),
                None => field.clone(),
            };
            let _ = writeln!(
                lines,
                "            .value({path}::{method}(), r.{field}.clone())"
            );
        }
        let _ = writeln!(lines, "    }}, &mut failures).await;");
    }
    let path = app.join("tests/copy.rs");
    if path.is_file() {
        // The new models' copies before the schema is dropped.
        return extend_test(&path, &lines, models.len(), |source, lines| {
            insert_before_first(source, "    Db::connect(&rebuild)", lines)
        });
    }
    text.push_str(&lines);
    let _ = write!(
        text,
        include_str!("../../templates/inspect/copy-test-end.rs"),
        tables = models.len()
    );
    write_new(&path, &text)
}

/// A test written before, given new lines (`insert`); said, when it cannot
/// be placed.
fn extend_test(
    path: &Path,
    lines: &str,
    more: usize,
    insert: impl Fn(&str, &str) -> Option<String>,
) -> Result {
    let source = std::fs::read_to_string(path)?;
    match insert(&source, lines) {
        Some(out) => {
            std::fs::write(path, more_tables(&out, more))?;
            println!("  edited {}", path.display());
        }
        None => println!(
            "  NOT edited {}: it is not as inspect wrote it; add by hand:\n{lines}",
            path.display()
        ),
    }
    Ok(())
}

/// `text` before the first line that starts with `prefix`; `None` when no
/// line does.
fn insert_before_first(source: &str, prefix: &str, text: &str) -> Option<String> {
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        if line.starts_with(prefix) {
            let mut out = source.to_owned();
            out.insert_str(offset, text);
            return Some(out);
        }
        offset += line.len();
    }
    None
}

/// The number in "from N tables" raised by `more`.
fn more_tables(source: &str, more: usize) -> String {
    for (at, _) in source.match_indices(" from ") {
        let start = at + 6;
        let digits = source[start..]
            .chars()
            .take_while(char::is_ascii_digit)
            .count();
        if let Ok(n) = source[start..start + digits].parse::<usize>()
            && source[start + digits..].starts_with(" tables")
        {
            return format!(
                "{}{}{}",
                &source[..start],
                n + more,
                &source[start + digits..]
            );
        }
    }
    source.to_owned()
}
