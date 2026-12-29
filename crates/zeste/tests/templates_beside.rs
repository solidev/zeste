//! `#[zeste::template("list.html")]`: templates beside the Rust that names
//! them (`tests/templates_beside/`), a page set's in its folder and a
//! page function's beside its file, rendered; askama's options passed
//! on; `extends` into the crate's templates, `include` beside, below and
//! above.
#![cfg(feature = "pages")]

use askama::Template;

#[path = "templates_beside/books/mod.rs"]
mod books;

/// A page function's template, beside this file's folder's module.
#[zeste::template("templates_beside/home.html")]
struct Home {
    greeting: &'static str,
}

#[test]
fn a_template_beside_its_rust() {
    let list = books::BookList {
        title: "Books",
        books: vec!["Dune", "Solaris"],
    };
    let html = list.render().unwrap();
    assert!(html.starts_with("<html><body><h1>Books</h1>"), "{html}");
    assert!(
        html.contains("<ul><li>Dune</li><li>Solaris</li></ul>"),
        "{html}"
    );
    assert!(html.contains("<p>a note beside, in a folder</p>"), "{html}");
    assert!(
        html.contains("<footer>shared, a folder up</footer>"),
        "{html}"
    );
    let rows = books::BookRows {
        books: vec!["Dune"],
    };
    assert_eq!(rows.render().unwrap(), "<ul><li>Dune</li></ul>");
    assert_eq!(
        books::Note.render().unwrap().trim(),
        "<p>a note beside, in a folder</p>"
    );
    let home = Home { greeting: "Hello" };
    assert_eq!(home.render().unwrap().trim(), "<p>Hello</p>");
}
