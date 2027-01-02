//! The text of zeste's compile errors, frozen.
//!
//! A mistake zeste refuses when the code compiles is documented as a
//! doctest marked `compile_fail` (in `model_checks`, `parameter_checks`,
//! `operation_checks`…). Such a doctest only says that the code does not
//! compile: not why, and not what the developer is told. A change of a
//! derive could turn a sentence into a wall of types, or make the code
//! fail for another reason, and the doctest would still pass.
//!
//! So each of those blocks says what it must be told, in a comment:
//!
//! ```text
//! // error: `hide(nmae)`: `nmae` is not a field of the resource's output
//! ```
//!
//! and this test compiles every block and holds it to its comments, both
//! ways: each `// error:` text must be found in one of the block's
//! errors, and each error must hold one of those texts. So a block
//! without a comment is refused (a compile error is designed, message
//! included: the book, "Working on zeste"), and so is an error that comes
//! besides the one meant: noise is what a developer reads first.
//!
//! What is compared is zeste's own sentence, not the compiler's frame
//! around it, which changes from one version of Rust to the next; nor
//! whether a type of the block is named by its path (`main::Region`, as
//! Rust 1.101 says some) or not.
//!
//! An error that only some versions of Rust tell, besides another that
//! says the same, is `// error, by some versions of Rust: …`: it may be
//! told or not.
//!
//! The blocks are built as the binaries of one small crate, in a target
//! directory of its own (`target/tmp/errors`): slow the first time, a few
//! seconds after. Its `locale/` is zeste-translate's, for the blocks of
//! `tr!`; a block of zeste-translate's `fixtures/<name>/blocks.rs` is built
//! with that folder's `locale/` and `workspace.toml` (`strict`, a broken
//! `.po`). A block that needs a feature of zeste says it in a
//! comment (`// features: nested-routes`): the blocks of each set of
//! features are built in turn, with those features turned on; the others
//! without (a block that refuses what a feature allows).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Before an error that not every version of Rust tells.
const POSSIBLE: &str = "// error, by some versions of Rust: ";

/// One `compile_fail` block of the documentation.
struct Case {
    /// `model_checks_03`: the binary it is built as.
    name: String,
    /// `src/model_checks.rs:120`: where it starts.
    at: String,
    code: String,
    /// What its `// error:` comments say.
    expected: Vec<String>,
    /// What its `// error, by some versions of Rust:` comments say.
    possible: Vec<String>,
    /// The features of zeste it is built with (`// features: …`).
    features: Vec<String>,
    /// The fixture it is built in: a folder of zeste-translate's
    /// `fixtures/` (its `locale/`, its `workspace.toml`), for a block that
    /// needs other catalogues or settings than the others'.
    fixture: Option<PathBuf>,
}

/// The text of a documentation line, without its `//!` or `///`.
fn documented(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let text = line
        .strip_prefix("//!")
        .or_else(|| line.strip_prefix("///"))?;
    Some(text.strip_prefix(' ').unwrap_or(text))
}

/// The `compile_fail` blocks of a source file of the crate `krate`
/// (`zeste-core`, `zeste-auth`).
fn cases(krate: &str, file: &Path) -> Vec<Case> {
    let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
    let source = std::fs::read_to_string(file).unwrap();
    let mut cases = Vec::new();
    let mut open: Option<(usize, Vec<String>)> = None;
    for (number, line) in source.lines().enumerate() {
        let Some(text) = documented(line) else {
            open = None;
            continue;
        };
        match &mut open {
            None if text.trim() == "```compile_fail" => open = Some((number + 1, Vec::new())),
            None => {}
            Some((start, lines)) if text.trim() == "```" => {
                let told = |mark: &str| -> Vec<String> {
                    let said = lines.iter().filter_map(|l| l.split_once(mark));
                    said.map(|(_, said)| pathless(said.trim())).collect()
                };
                let (expected, possible) = (told("// error: "), told(POSSIBLE));
                let features = lines
                    .iter()
                    .filter_map(|l| l.split_once("// features: "))
                    .flat_map(|(_, named)| named.split(','))
                    .map(|feature| feature.trim().to_owned())
                    .filter(|feature| !feature.is_empty())
                    .collect();
                cases.push(Case {
                    name: format!("{}{stem}_{:02}", prefix(krate), cases.len() + 1),
                    at: format!("{krate}/src/{stem}.rs:{start}"),
                    code: lines.join("\n"),
                    expected,
                    possible,
                    features,
                    fixture: None,
                });
                open = None;
            }
            // A line the documentation hides is code all the same.
            Some((_, lines)) => lines.push(match text {
                "#" => String::new(),
                hidden => hidden.strip_prefix("# ").unwrap_or(hidden).to_owned(),
            }),
        }
    }
    cases
}

/// A sentence with the block's own types named alone: `Region` for
/// `main::Region`, which depends on the version of Rust.
fn pathless(said: &str) -> String {
    said.replace("main::", "")
}

/// What a crate's binaries are named after: none for zeste's own.
fn prefix(krate: &str) -> String {
    match krate {
        "zeste-core" => String::new(),
        other => format!("{}_", other.replace('-', "_")),
    }
}

/// The crates whose compile errors are frozen here: zeste's, and the
/// plugins' of their own crates (`zeste-auth`'s `.me::<Out, In>()`).
const CRATES: &[&str] = &[
    "zeste-core",
    "zeste-pages",
    "zeste-audit",
    "zeste-auth",
    "zeste-translate",
];

/// Every block of each crate's `src/*.rs`, in the files' order.
fn all_cases(manifest: &Path) -> Vec<Case> {
    let mut all = Vec::new();
    for krate in CRATES {
        let mut files: Vec<PathBuf> =
            std::fs::read_dir(manifest.join("..").join(krate).join("src"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.extension().is_some_and(|e| e == "rs"))
                .collect();
        files.sort();
        all.extend(files.iter().flat_map(|file| cases(krate, file)));
    }
    all.extend(fixture_cases(manifest));
    all
}

/// The blocks of zeste-translate's fixtures: each folder of its
/// `fixtures/`, its `blocks.rs` (not compiled by cargo: its blocks fail
/// only in their fixture, so they are not doctests).
fn fixture_cases(manifest: &Path) -> Vec<Case> {
    let root = manifest.join("../zeste-translate/fixtures");
    let mut folders: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.join("blocks.rs").is_file())
        .collect();
    folders.sort();
    let mut all = Vec::new();
    for folder in folders {
        let name = folder.file_name().unwrap().to_string_lossy().into_owned();
        for mut case in cases(&format!("fixture-{name}"), &folder.join("blocks.rs")) {
            case.at = case.at.replace(
                &format!("fixture-{name}/src/"),
                &format!("zeste-translate/fixtures/{name}/"),
            );
            case.fixture = Some(folder.clone());
            all.push(case);
        }
    }
    all
}

/// The crate the blocks are built in: one binary each, zeste with
/// `features` besides those every block has.
fn write_project(manifest: &Path, project: &Path, cases: &[&Case], set: &Set) {
    let features = &set.0;
    let bins = project.join("src/bin");
    // Only what this run writes is built: a block that is gone leaves no
    // binary behind.
    if bins.exists() {
        for stale in std::fs::read_dir(&bins).unwrap() {
            std::fs::remove_file(stale.unwrap().path()).unwrap();
        }
    }
    std::fs::create_dir_all(&bins).unwrap();
    std::fs::write(
        project.join("Cargo.toml"),
        format!(
            "[package]\nname = \"zeste-errors\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
             publish = false\n\n[dependencies]\n\
             zeste = {{ path = {:?}, features = [\"testing\"{}] }}\n\
             zeste-auth = {{ path = {:?} }}\n\
             serde = {{ version = \"1\", features = [\"derive\"] }}\n\n[workspace]\n{}",
            manifest.display().to_string(),
            features
                .iter()
                .map(|feature| format!(", {feature:?}"))
                .collect::<String>(),
            manifest.join("../zeste-auth").display().to_string(),
            fixture_file(set, "workspace.toml")
        ),
    )
    .unwrap();
    // The catalogues `tr!` reads (`locale/<code>.po` beside the crate's
    // Cargo.toml): zeste-translate's, which its blocks are written for, or
    // the fixture's.
    let locale = project.join("locale");
    let _ = std::fs::remove_dir_all(&locale);
    std::fs::create_dir_all(&locale).unwrap();
    let from = match &set.1 {
        Some(fixture) if fixture.join("locale").is_dir() => fixture.join("locale"),
        _ => manifest.join("../zeste-translate/locale"),
    };
    copy_tree(&from, &locale);
    // The versions the workspace builds with: nothing to resolve or fetch.
    let lock = manifest.join("../../Cargo.lock");
    if lock.is_file() {
        std::fs::copy(lock, project.join("Cargo.lock")).unwrap();
    }
    for case in cases {
        // As a doctest: the block is the body of `main`.
        let code = format!(
            "#![allow(unused, dead_code)]\nfn main() {{\n{}\n}}\n",
            case.code
        );
        std::fs::write(bins.join(format!("{}.rs", case.name)), code).unwrap();
    }
}

/// The files of `from` copied into `to`, folders included (an
/// application's `locale/<library>/`).
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for file in std::fs::read_dir(from).unwrap() {
        let path = file.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        match path.is_dir() {
            true => copy_tree(&path, &target),
            false => drop(std::fs::copy(&path, target).unwrap()),
        }
    }
}

/// The blocks built together: zeste's features, and their fixture.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Set(Vec<String>, Option<PathBuf>);

/// A file of the set's fixture (`workspace.toml`), empty without one.
fn fixture_file(set: &Set, name: &str) -> String {
    set.1
        .as_ref()
        .and_then(|fixture| std::fs::read_to_string(fixture.join(name)).ok())
        .unwrap_or_default()
}

/// The errors of each binary: what the compiler said, one text per error.
fn build(project: &Path) -> BTreeMap<String, Vec<String>> {
    let output = Command::new(env!("CARGO"))
        .args(["check", "--bins", "--keep-going", "--message-format=json"])
        .current_dir(project)
        .env("CARGO_TARGET_DIR", project.join("target"))
        // The flags of the build this test is part of are not the blocks'.
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .output()
        .expect("cargo runs");
    let mut errors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if message["reason"] != "compiler-message" || message["message"]["level"] != "error" {
            continue;
        }
        let (Some(target), Some(said)) = (
            message["target"]["name"].as_str(),
            message["message"]["message"].as_str(),
        ) else {
            continue;
        };
        if said.starts_with("aborting due to") {
            continue;
        }
        // The notes and labels are part of what the developer reads.
        let rendered = message["message"]["rendered"].as_str().unwrap_or(said);
        errors
            .entry(target.to_owned())
            .or_default()
            .push(pathless(&format!("{said}\n{rendered}")));
    }
    if errors.is_empty() {
        panic!(
            "no block gave an error: the crate they are built in does not build.\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    errors
}

#[test]
fn each_compile_error_says_what_its_documentation_says() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let project = Path::new(env!("CARGO_TARGET_TMPDIR")).join("errors");
    let cases = all_cases(manifest);
    assert!(cases.len() >= 30, "only {} blocks found", cases.len());
    // The blocks of each set of features, in turn, in one target
    // directory: zeste is built once per set.
    let mut sets: Vec<Set> = cases
        .iter()
        .map(|case| Set(case.features.clone(), case.fixture.clone()))
        .collect();
    sets.sort();
    sets.dedup();
    let mut errors = BTreeMap::new();
    for set in &sets {
        let built: Vec<&Case> = cases
            .iter()
            .filter(|c| c.features == set.0 && c.fixture == set.1)
            .collect();
        write_project(manifest, &project, &built, set);
        errors.extend(build(&project));
    }

    let mut problems = Vec::new();
    for case in &cases {
        let said = errors.get(&case.name).map(Vec::as_slice).unwrap_or(&[]);
        let first = |text: &String| text.lines().next().unwrap_or("").to_owned();
        let heard: Vec<String> = said.iter().map(first).collect();
        if said.is_empty() {
            problems.push(format!("{}: compiles, and must not", case.at));
        } else if case.expected.is_empty() {
            problems.push(format!(
                "{}: no `// error:` comment says what it must be told. It is told:\n    {}",
                case.at,
                heard.join("\n    ")
            ));
        }
        for expected in &case.expected {
            if !said.iter().any(|text| text.contains(expected.as_str())) {
                problems.push(format!(
                    "{}: is not told `{expected}`. It is told:\n    {}",
                    case.at,
                    heard.join("\n    ")
                ));
            }
        }
        // Nothing besides: an error no comment speaks of.
        if !case.expected.is_empty() {
            for text in said {
                let mut known = case.expected.iter().chain(&case.possible);
                if !known.any(|e| text.contains(e.as_str())) {
                    problems.push(format!(
                        "{}: is also told, and no `// error:` comment says so:\n    {}",
                        case.at,
                        first(text)
                    ));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} of {} compile errors are not what their documentation says:\n\n{}",
        problems.len(),
        cases.len(),
        problems.join("\n\n")
    );
}
