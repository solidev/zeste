//! A page set's paths per language: `path(Fr = "livres", En = "books")`,
//! its forms' words too; a language the set names no path in is served at
//! the master's path, which `zeste check` warns of. The book's "Page sets"
//! quotes it.
#![cfg(all(
    feature = "testing",
    feature = "pages",
    feature = "cli",
    feature = "i18n"
))]

use zeste::pages::{DetailTemplate, ListTemplate, Listed, PageCall, PageError, Pages};
use zeste::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}

#[derive(Debug, Clone, Model)]
#[model(table = "psl_book")]
pub struct Book {
    pub id: BookId,
    pub slug: String,
    pub title: String,
}

// ANCHOR: set
/// The catalogue in French at the root, in English under `/en`; Spanish
/// has no words yet: `/es/livres`, warned of.
#[derive(zeste::pages::PageSet)]
#[pages(
    model = Book,
    lang = Lang,
    path(Fr = "livres", En = "books"),
    name = "books",
    lookup = slug,
    list(template = Titles),
    detail(template = Title),
    delete(template = Title, path(Fr = "supprimer", En = "remove")),
)]
#[rule(anyone, actions(list, detail))]
#[rule(staff)]
pub struct BookPages;
// ANCHOR_END: set

/// The list: its titles.
pub struct Titles(Vec<String>);

impl std::fmt::Display for Titles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.join(", "))
    }
}

impl ListTemplate<Book, Lang> for Titles {
    async fn new(list: Listed<Book>, _: &PageCall<Lang>) -> Result<Titles, PageError> {
        Ok(Titles(list.rows.into_iter().map(|b| b.title).collect()))
    }
}

/// A book: its title.
pub struct Title(String);

impl std::fmt::Display for Title {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl DetailTemplate<Book, Lang> for Title {
    async fn new(book: Book, _: &PageCall<Lang>) -> Result<Title, PageError> {
        Ok(Title(book.title))
    }
}

fn app() -> zeste::Application {
    zeste::Application::new("Library", "1").with(Pages::<Lang>::new().set::<BookPages>())
}

#[test]
fn a_page_sets_paths_in_each_language() {
    let routes = zeste::cli::routes(&app());
    for path in [
        "/livres ",
        "/en/books ",
        "/livres/{slug} ",
        "/en/books/{slug} ",
        "/livres/{slug}/supprimer ",
        "/en/books/{slug}/remove ",
        // Spanish: the master's paths, under its prefix.
        "/es/livres ",
        "/es/livres/{slug}/supprimer ",
    ] {
        assert!(routes.contains(path), "{path}\n{routes}");
    }
    let warnings = app().plugin_warnings().join("\n");
    assert!(
        warnings.contains(
            "the page `books:list` has no path in `es`: served at the master's (`livres`)"
        ),
        "{warnings}"
    );
    assert!(app().plugin_problems().is_empty());
}
