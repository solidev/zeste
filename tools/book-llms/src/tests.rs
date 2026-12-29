//! The links made relative to the book's root, the pages read from
//! mdbook's JSON, and AGENTS.md's checks.

use serde_json::json;

use crate::agents::{Block, blocks, paths, quoted};
use crate::links::{resolve, rewrite};
use crate::pages::{Item, first_sentence, read};

#[test]
fn links_are_made_relative_to_the_root() {
    assert_eq!(
        resolve("conditions.md#null", "queries", "queries/running.html"),
        "queries/conditions.html#null"
    );
    assert_eq!(
        resolve("../api/zeste/index.html", "queries", "queries/running.html"),
        "api/zeste/index.html"
    );
    assert_eq!(
        resolve("#all", "queries", "queries/running.html"),
        "queries/running.html#all"
    );
    assert_eq!(
        resolve("https://x.org/a.md", "q", "q/r.html"),
        "https://x.org/a.md"
    );
    assert_eq!(resolve("cli.md", "", "intro.html"), "cli.html");
}

#[test]
fn fenced_code_is_left_alone() {
    let page = "See [this](a.md).\n```rust\nlet x = v[0](1);\n```\nAnd [that](#b).\n";
    assert_eq!(
        rewrite(page, "models/index.md"),
        "See [this](models/a.html).\n```rust\nlet x = v[0](1);\n```\nAnd [that](models/index.html#b).\n"
    );
}

#[test]
fn pages_follow_the_summary() {
    let book = json!({"items": [
        {"Chapter": {"name": "Intro", "content": "# Intro\n\nA [book](a.md). More.\n",
                     "path": "introduction.md", "sub_items": []}},
        {"PartTitle": "The data"},
        {"Chapter": {"name": "Queries", "content": "# Q\n", "path": "queries/index.md",
                     "sub_items": [{"Chapter": {"name": "Conditions", "content": "",
                                    "path": "queries/conditions.md", "sub_items": []}}]}},
        "Separator",
        {"Chapter": {"name": "Working on zeste", "content": "", "path": "contributing.md",
                     "sub_items": []}},
    ]});
    let items = read(&book, &["contributing.md"]).unwrap();
    let names: Vec<_> = items
        .iter()
        .map(|item| match item {
            Item::Part(title) => format!("part {title}"),
            Item::Page { name, .. } => name.clone(),
        })
        .collect();
    assert_eq!(
        names,
        ["Intro", "part The data", "Queries", "Queries: Conditions"]
    );
    let Item::Page { content, .. } = &items[0] else {
        panic!("a page")
    };
    assert_eq!(first_sentence(content).as_deref(), Some("A book."));
}

#[test]
fn a_quoting_block_is_found_by_its_first_line() {
    let text =
        "```rust\n// from: sample/x.rs\nfn a() {}\n```\n\n```rust\nfn b() {}\n// from: no\n```\n";
    assert_eq!(
        blocks(text),
        [Block {
            source: "sample/x.rs".into(),
            line: 2,
            lines: vec!["fn a() {}".into()],
        }]
    );
}

#[test]
fn a_quote_is_the_files_lines_in_order() {
    let repo = std::env::temp_dir().join(format!("book-llms-{}", std::process::id()));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("x.rs"), "fn a() {\n    one();\n    two();\n}\n").unwrap();
    let block = |lines: &[&str]| Block {
        source: "x.rs".into(),
        line: 1,
        lines: lines.iter().map(|l| l.to_string()).collect(),
    };
    assert!(quoted(&block(&["fn a() {", "// …", "two();", "}"]), &repo).is_ok());
    assert!(quoted(&block(&["two();", "one();"]), &repo).is_err());
    assert!(quoted(&block(&["three();"]), &repo).is_err());
    std::fs::remove_dir_all(&repo).unwrap();
}

#[test]
fn paths_of_the_repository_are_found() {
    let text = "Read `book/src/cli.md`, sample/src/lib.rs, and crates/catalog/x (a project's); \
                `queries/index.md`, `cli.md`, not `AGENTS.md`.";
    assert_eq!(
        paths(text),
        [
            "book/src/cli.md",
            "sample/src/lib.rs",
            "book/src/queries/index.md"
        ]
    );
}
