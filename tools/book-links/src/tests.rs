//! The preprocessor's unit tests: reading rustdoc's HTML, resolving paths,
//! rewriting a chapter.

use std::collections::HashMap;
use std::path::PathBuf;

use super::*;
use crate::index::{Index, kind_of, links_in, normalize};
use crate::page::Page;

#[test]
fn the_book_of_either_mdbook() {
    // mdbook 0.5 names the book's chapters `items`, 0.4 `sections`.
    let mut v05 = serde_json::json!({"items": [{"Chapter": {}}]});
    assert!(chapters(&mut v05).unwrap().is_array());
    let mut v04 = serde_json::json!({"sections": [], "__non_exhaustive": null});
    assert!(chapters(&mut v04).unwrap().is_array());
    assert!(chapters(&mut serde_json::json!({"chapters": []})).is_err());
}

#[test]
fn paths_normalize() {
    assert_eq!(
        normalize("zeste/../zeste_query/index.html"),
        "zeste_query/index.html"
    );
    assert_eq!(kind_of("zeste_query/query/struct.Query.html"), "struct");
    assert_eq!(kind_of("zeste_query/index.html"), "mod");
}

#[test]
fn links_are_read() {
    let html = r#"<li><a href="query/struct.Query.html">query::Query</a></li>"#;
    assert_eq!(
        links_in(html),
        vec![(
            "query/struct.Query.html".to_string(),
            "query::Query".to_string()
        )]
    );
}

fn index() -> Index {
    let mut index = Index {
        docs: PathBuf::from("/nowhere"),
        items: HashMap::new(),
        aliases: HashMap::new(),
    };
    index.add("zeste".into(), "zeste/index.html".into());
    index.add("zeste_query".into(), "zeste_query/index.html".into());
    index.add(
        "zeste_query::query::Query".into(),
        "zeste_query/query/struct.Query.html".into(),
    );
    // zeste_query's `pub use query::Query;`, read from its index.html.
    index.add(
        "zeste_query::Query".into(),
        "zeste_query/query/struct.Query.html".into(),
    );
    index.add("zeste::Model".into(), "zeste/trait.Model.html".into());
    index.add("zeste::Model".into(), "zeste/derive.Model.html".into());
    index
        .aliases
        .insert("zeste::query".into(), "zeste_query".into());
    index
}

#[test]
fn paths_resolve_through_reexports() {
    let index = index();
    assert_eq!(
        index.resolve("zeste::query::Query").unwrap().0,
        "zeste_query/query/struct.Query.html"
    );
    assert_eq!(
        index.resolve("zeste::query").unwrap().0,
        "zeste_query/index.html"
    );
    assert!(index.resolve("zeste::query::Nothing").is_err());
    assert!(
        index
            .resolve("zeste::Model")
            .unwrap_err()
            .contains("derive@zeste::Model")
    );
    assert_eq!(
        index.resolve("derive@zeste::Model").unwrap().0,
        "zeste/derive.Model.html"
    );
}

#[test]
fn chapters_are_rewritten() {
    let index = index();
    let page = Page {
        index: &index,
        base: "api/",
        depth: 1,
        source: PathBuf::from("/nowhere"),
        name: "queries/x.md".into(),
    };
    let mut errors = Vec::new();
    let text = "A [`Query`](api:zeste::query::Query) and [`zeste::query::Query`].\n\
                    ```rust\n[`zeste::query::Query`]\n```\n\
                    `` [`x`](api:zeste::nothing) `` [`trait@zeste::Model`]\n";
    let out = page.rewrite(text, &mut errors);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        out,
        "A [`Query`](../api/zeste_query/query/struct.Query.html \"zeste::query::Query\") \
             and [`zeste::query::Query`](../api/zeste_query/query/struct.Query.html \"zeste::query::Query\").\n\
             ```rust\n[`zeste::query::Query`]\n```\n\
             `` [`x`](api:zeste::nothing) `` [`zeste::Model`](../api/zeste/trait.Model.html \"zeste::Model\")\n"
    );
    page.rewrite("[`zeste::query::Nope`]\n", &mut errors);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("queries/x.md: `zeste::query::Nope` resolves to nothing"));
}

#[test]
fn docs_rs_base() {
    let index = index();
    let page = Page {
        index: &index,
        base: "https://docs.rs/{crate}/0.0.1/",
        depth: 1,
        source: PathBuf::from("/nowhere"),
        name: "x.md".into(),
    };
    assert_eq!(
        page.url("zeste::query::Query", "", &mut Vec::new()),
        "https://docs.rs/zeste-query/0.0.1/zeste_query/query/struct.Query.html"
    );
}

/// A documentation on disk, under the workspace's `target/`: each file's
/// path and text.
fn docs_on_disk(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/book-links-tests")
        .join(name);
    let _ = std::fs::remove_dir_all(&root);
    for (path, text) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    root
}

#[test]
fn a_crate_reexported_as_a_module_is_followed_linked_or_not() {
    // rustdoc links `pub use zeste_api as api;` to the crate's page, or, in
    // a documentation built in pieces, writes it as text: both are read.
    for (name, reexport) in [
        (
            "linked",
            r#"pub use <a class="mod" href="../zeste_api/index.html" title="mod zeste_api">zeste_api</a> as api;"#,
        ),
        ("unlinked", "pub use zeste_api as api;"),
    ] {
        let docs = docs_on_disk(
            name,
            &[
                ("zeste/all.html", ""),
                (
                    "zeste/index.html",
                    &format!("<dt id=\"reexport.api\"><code>{reexport}</code></dt>"),
                ),
                (
                    "zeste_api/all.html",
                    r#"<li><a href="struct.Identity.html">Identity</a></li>"#,
                ),
                ("zeste_api/index.html", ""),
                ("zeste_api/struct.Identity.html", ""),
            ],
        );
        let index = Index::load(&docs).unwrap();
        assert_eq!(
            index.resolve("zeste::api::Identity").map(|(file, _)| file),
            Ok("zeste_api/struct.Identity.html".to_string()),
            "{name}"
        );
    }
}
