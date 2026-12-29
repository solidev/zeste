//! An author's page, with their books: a page set of one page.

use catalog_models::{Author, Book};
use zeste::pages::{DetailTemplate, PageCall, PageError, PageSet};
use zeste::prelude::*;

// ANCHOR: set
/// Everyone may read an author's page.
#[derive(PageSet)]
#[pages(model = Author, path = "authors", lookup = slug, detail(template = AuthorDetail))]
#[rule(anyone)]
pub struct AuthorPages;

/// An author, and their books: another query, made by the template.
#[zeste::template("detail.html")]
pub struct AuthorDetail {
    pub author: Author,
    pub books: Vec<(String, String)>,
}

impl DetailTemplate<Author> for AuthorDetail {
    async fn new(author: Author, page: &PageCall) -> Result<Self, PageError> {
        let query = Query::<Book>::new()
            .filter(Book::author_id().eq(author.id))
            .order_by([Book::year().asc()]);
        let books = page.ctx.db.all(&query).await?;
        let books = books
            .into_iter()
            .map(|b| (b.title, page.url("books:detail", &[("slug", &b.slug)])))
            .collect();
        Ok(AuthorDetail { author, books })
    }
}
// ANCHOR_END: set
