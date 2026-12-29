//! The preprocessor's unit tests: settings, pages, drawing (with `d2`
//! when it is installed).

use std::path::{Path, PathBuf};

use super::*;
use crate::pages::{Pages, options};
use crate::render::render;
use crate::settings::Settings;

#[test]
fn the_book_of_either_mdbook() {
    // mdbook 0.5 names the book's chapters `items`, 0.4 `sections`.
    let mut v05 = serde_json::json!({"items": [{"Chapter": {}}]});
    assert!(chapters(&mut v05).unwrap().is_array());
    let mut v04 = serde_json::json!({"sections": [], "__non_exhaustive": null});
    assert!(chapters(&mut v04).unwrap().is_array());
    assert!(chapters(&mut serde_json::json!({"chapters": []})).is_err());
}

fn settings(table: Value) -> Settings {
    Settings::read(Path::new("/book"), &table).unwrap()
}

#[test]
fn options_are_read() {
    assert_eq!(
        options(r#"title="A request, through zeste" layout=tala"#).unwrap(),
        vec![
            ("title".to_owned(), "A request, through zeste".to_owned()),
            ("layout".to_owned(), "tala".to_owned())
        ]
    );
    assert!(options("title").is_err());
    assert!(options(r#"title="open"#).is_err());
}

#[test]
fn the_defaults() {
    let s = settings(Value::Null);
    assert_eq!(s.layout, "tala");
    assert_eq!(s.output_dir, "d2");
    assert_eq!(s.cache, PathBuf::from("/book/../target/book-d2"));
    assert_eq!(s.themes.len(), 5);
    assert!(s.link);
}

#[test]
fn settings_are_checked() {
    let bad = [
        serde_json::json!({"layout": "circo"}),
        serde_json::json!({"output-dir": "../out"}),
        serde_json::json!({"themes": {"light": "white"}}),
        serde_json::json!({"pad": "wide"}),
    ];
    for table in bad {
        assert!(
            Settings::read(Path::new("/book"), &table).is_err(),
            "{table}"
        );
    }
}

#[test]
fn a_block_becomes_a_figure() {
    let s = settings(serde_json::json!({
        "themes": {"navy": 200, "light": 0},
        "class": "diagram",
        "theme-class": "for-",
        "link": false,
    }));
    let mut pages = Pages::new(&s, "src");
    let page = "# A\n\n```d2 title=\"a <b>\" layout=elk\na -> b\n```\n\nafter\n";
    let out = pages.rewrite(page, "src/x/a.md", 1);
    assert!(pages.errors.is_empty(), "{:?}", pages.errors);
    assert!(
        out.starts_with(
            "# A\n\n\n<figure class=\"diagram\">\n<img class=\"for-light\" src=\"../d2/"
        )
    );
    assert!(out.contains("<img class=\"for-navy\""));
    assert!(out.contains("alt=\"a &lt;b&gt;\""));
    assert!(out.ends_with("<figcaption>a &lt;b&gt;</figcaption>\n</figure>\n\n\nafter\n"));
    // One drawing per D2 theme, laid out as asked.
    assert_eq!(pages.jobs.len(), 2);
    assert!(pages.jobs.values().all(|j| j.layout == "elk"));
    assert!(
        pages
            .jobs
            .values()
            .all(|j| j.source == "a -> b\nstyle.fill: transparent\n")
    );
}

#[test]
fn themes_drawn_alike_share_a_file() {
    let s = settings(serde_json::json!({"themes": {"coal": 200, "ayu": 200}}));
    let mut pages = Pages::new(&s, "src");
    pages.rewrite("```d2 title=\"t\"\na\n```\n", "src/a.md", 0);
    assert_eq!(pages.jobs.len(), 1);
}

#[test]
fn other_blocks_are_left_alone() {
    let s = settings(Value::Null);
    let mut pages = Pages::new(&s, "src");
    let page = "````markdown\n```d2\nnot a diagram\n```\n````\n~~~d2x\n~~~\n";
    assert_eq!(pages.rewrite(page, "src/a.md", 0), page);
    assert!(pages.jobs.is_empty() && pages.errors.is_empty());
}

#[test]
fn a_block_in_a_list_keeps_its_indent() {
    let s = settings(serde_json::json!({"link": true}));
    let mut pages = Pages::new(&s, "src");
    let out = pages.rewrite("- item\n\n  ```d2 title=\"t\"\n  a\n  ```\n", "src/a.md", 0);
    assert!(out.contains("\n  <figure class=\"d2\">\n  <a class=\"d2-light\" href=\"d2/"));
    assert!(pages.jobs.values().all(|j| j.source.starts_with("a\n")));
}

#[test]
fn mistakes_name_the_page_and_line() {
    let s = settings(Value::Null);
    let mut pages = Pages::new(&s, "src");
    pages.rewrite(
        "\n```d2\na\n```\n```d2 title=\"t\" size=2\na\n```\n```d2 title=\"t\"\na\n",
        "src/a.md",
        0,
    );
    assert_eq!(pages.errors.len(), 3, "{:?}", pages.errors);
    assert!(pages.errors[0].starts_with("src/a.md:2: a diagram has a title"));
    assert!(pages.errors[1].starts_with("src/a.md:5: unknown option `size`"));
    assert!(pages.errors[2].starts_with("src/a.md:8: the d2 block is not closed"));
}

/// With D2 on PATH: drawn once, then read from the cache.
#[test]
fn drawn_once() {
    let mut s = settings(Value::Null);
    if s.locate_d2("d2").is_err() {
        eprintln!("no d2 on PATH: not drawn");
        return;
    }
    let dir = std::env::temp_dir().join(format!("book-d2-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    s.cache = dir.clone();
    let mut pages = Pages::new(&s, "src");
    pages.rewrite("```d2 title=\"t\"\na -> b\n```\n", "src/a.md", 0);
    let jobs = std::mem::take(&mut pages.jobs);
    let files: Vec<String> = jobs.keys().cloned().collect();
    assert!(render(&s, jobs).is_empty());
    for file in &files {
        let svg = std::fs::read_to_string(dir.join(file)).unwrap();
        assert!(svg.contains("<svg"));
    }
    // Drawn again from the cache: no job left to run.
    let mut pages = Pages::new(&s, "src");
    pages.rewrite("```d2 title=\"t\"\na -> b\n```\n", "src/a.md", 0);
    let missing = pages.jobs.keys().filter(|f| !dir.join(f).is_file()).count();
    assert_eq!(missing, 0);
    // A refused diagram says D2's message.
    let mut pages = Pages::new(&s, "src");
    pages.rewrite("```d2 title=\"bad\"\na -> {\n```\n", "src/a.md", 0);
    let errors = render(&s, std::mem::take(&mut pages.jobs));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].starts_with("src/a.md:1, \"bad\": D2 refuses the diagram"));
    std::fs::remove_dir_all(&dir).unwrap();
}
