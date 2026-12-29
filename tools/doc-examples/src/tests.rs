//! A repository written for the test, checked and written.

use std::path::PathBuf;

use crate::{allow, run};

const PROJECT: &str = "\
pub fn app() -> App {
    // ANCHOR: chain
    App::new()
        // ANCHOR: one
        .with(One)
        // ANCHOR_END: one

        .with(Two)
    // ANCHOR_END: chain
}
";

/// A repository with `lib` as its only crate's `src/lib.rs`, in a folder of
/// the test's own.
fn repo(name: &str, lib: &str, allowed: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp/doc-examples")
        .join(name);
    let _ = std::fs::remove_dir_all(&root);
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("crates/one/src/lib.rs", lib);
    write("examples/app/src/lib.rs", PROJECT);
    write(allow::FILE, allowed);
    root
}

/// What `run` refuses, by the text of its error.
fn refused(name: &str, lib: &str, allowed: &str) -> String {
    run(&repo(name, lib, allowed), false).unwrap_err()
}

const COPY: &str = "\
impl App {
    /// An application:
    ///
    /// ```ignore
    /// # // from: examples/app/src/lib.rs#chain
    /// App::new()
    ///     .with(One)
    ///
    ///     .with(Two)
    /// ```
    pub fn with() {}
}
";

#[test]
fn a_copy_is_its_source() {
    let summary = run(&repo("copy", COPY, ""), false).unwrap();
    assert_eq!(
        summary,
        "doc-examples: 1 copies, 0 allowed without a source"
    );
}

#[test]
fn a_block_that_drifted_is_refused_then_written() {
    let drifted = COPY.replace(".with(Two)", ".with(Three)");
    let root = repo("drifted", &drifted, "");
    let error = run(&root, false).unwrap_err();
    assert!(
        error.contains("crates/one/src/lib.rs:4: the copy is not its source's"),
        "{error}"
    );
    assert!(
        error.contains("line 9 has `.with(Three)`, the source `.with(Two)`"),
        "{error}"
    );
    // Written, it is the source's, and the rest of the file as it was.
    run(&root, true).unwrap();
    let written = std::fs::read_to_string(root.join("crates/one/src/lib.rs")).unwrap();
    assert_eq!(written, COPY);
    run(&root, false).unwrap();
}

#[test]
fn a_block_with_only_its_source_is_filled() {
    let lib = "//! ```ignore\n//! # // from: examples/app/src/lib.rs#one\n//! ```\n";
    let root = repo("filled", lib, "");
    let error = run(&root, false).unwrap_err();
    assert!(
        error.contains("has nothing more, the source `.with(One)`"),
        "{error}"
    );
    run(&root, true).unwrap();
    let written = std::fs::read_to_string(root.join("crates/one/src/lib.rs")).unwrap();
    assert_eq!(
        written,
        "//! ```ignore\n//! # // from: examples/app/src/lib.rs#one\n//! .with(One)\n//! ```\n"
    );
}

#[test]
fn a_block_of_two_pieces() {
    let from = "/// # // from: examples/app/src/lib.rs#";
    let lib = format!(
        "/// ```ignore\n{from}one\n/// .with(One)\n///\n{from}one\n/// .with(One)\n/// ```\nfn f() {{}}\n"
    );
    run(&repo("pieces", &lib, ""), false).unwrap();
}

#[test]
fn a_source_that_is_not_there_is_refused() {
    let file = refused("file", &COPY.replace("app/src", "nothing/src"), "");
    assert!(
        file.contains("`examples/nothing/src/lib.rs`: No such file"),
        "{file}"
    );
    let anchor = refused("anchor", &COPY.replace("#chain", "#chains"), "");
    assert!(anchor.contains("no `// ANCHOR: chains` in it"), "{anchor}");
    let part = refused("part", &COPY.replace("#chain", ""), "");
    assert!(part.contains("names no part of its file"), "{part}");
}

#[test]
fn an_ignore_block_names_its_source_or_is_allowed() {
    let lib = "/// ```ignore\n/// a();\n/// ```\n/// ```\n/// b();\n/// ```\nfn f() {}\n";
    let error = refused("unsourced", lib, "");
    assert!(
        error.contains("crates/one/src/lib.rs:1: an `ignore` block"),
        "{error}"
    );
    assert!(error.ends_with("1 problem(s)"), "{error}");

    let entry = "# A comment.\ncrates/one/src/lib.rs a(); # it needs a machine of its own\n";
    run(&repo("allowed", lib, entry), false).unwrap();
}

#[test]
fn an_entry_not_needed_or_without_a_reason_is_refused() {
    let entry = "crates/one/src/lib.rs a(); # no longer there\n";
    let error = refused("stale", COPY, entry);
    assert!(error.contains("remove the entry"), "{error}");
    let error = refused("reason", COPY, "crates/one/src/lib.rs a();\n");
    assert!(error.contains("# <reason>"), "{error}");
}
