//! The books pages: their list, each one's page, the forms that write
//! them (a page set, `zeste add pages`). Their templates are beside this
//! file; `templates/` holds what every page shares (`base.html`,
//! `fields.html`).

use zeste::pages::{
    DetailTemplate, FormState, FormTemplate, ListTemplate, Listed, PageCall, PageError, PageSet,
};
use catalog_models::Book;
use catalog_models::Author;
use zeste::query::Query;

/// What a form writes of a book: generated from the model's columns,
/// as a resource's input.
#[zeste::input(model = Book, fields = all)]
pub struct BookForm;

/// Everyone may read the books; the staff writes them.
#[derive(PageSet)]
#[pages(
    model = Book,
    path = "books",
    name = "books",
    input = BookForm,
    list(template = BookList),
    detail(template = BookDetail),
    create(template = BookEdit),
    update(template = BookEdit),
    delete(template = BookDelete),
)]
#[rule(staff)]
#[rule(anyone, actions(list, detail))]
// A page set says, as a resource does (the book, "Page sets"):
// #[rule(authenticated, actions(list, detail))]  who reads which page
// #[search(Book::title(), unaccent)]             ?search=
// #[ordering(by(title, year), default("title"))] ?ordering=
// #[pages(.., lookup = slug)]                    /books/{slug}, not /books/{id}
// #[pages(.., filters = BookFilters)]            a filterset of the API's
// #[pages(.., own_pages)] and #[own_pages] impl  pages of its own
pub struct BookPages;

/// The list: a line per book, its URL written.
#[zeste::template("list.html")]
pub struct BookList {
    pub list: Listed<Line>,
    pub new: String,
}

/// A book as the list shows it.
pub struct Line {
    pub url: String,
    pub label: String,
}

impl ListTemplate<Book> for BookList {
    async fn new(list: Listed<Book>, page: &PageCall) -> Result<Self, PageError> {
        let list = list.map(|row| Line {
            url: url(page, "detail", &row),
            label: row.title,
        });
        let new = page.url("books:create", &[]);
        Ok(BookList { list, new })
    }
}

/// A book's page, with the links to change it and delete it.
#[zeste::template("detail.html")]
pub struct BookDetail {
    pub object: Book,
    pub edit: String,
    pub delete: String,
}

impl DetailTemplate<Book> for BookDetail {
    async fn new(object: Book, page: &PageCall) -> Result<Self, PageError> {
        let (edit, delete) = (url(page, "update", &object), url(page, "delete", &object));
        Ok(BookDetail { object, edit, delete })
    }
}

/// The form that creates a book, or changes one.
#[zeste::template("form.html")]
pub struct BookEdit {
    pub form: FormState,
    /// The authors to choose among: (key, label).
    pub author_options: Vec<(String, String)>,
}

impl FormTemplate<Book> for BookEdit {
    async fn new(form: FormState, _: Option<Book>, page: &PageCall) -> Result<Self, PageError> {
        // Every author: fine for some hundreds; past that, a select
        // filtered by another field, or a typeahead on the API's list.
        let author_options = page.ctx.db.all(&Query::<Author>::new()).await?;
        let author_options = author_options
            .into_iter()
            .map(|row| (zeste::pages::set::key_text(&row), row.name.to_string()))
            .collect();
        Ok(BookEdit { form, author_options })
    }
}

/// The page that asks to confirm a deletion.
#[zeste::template("delete.html")]
pub struct BookDelete {
    pub object: Book,
}

impl DetailTemplate<Book> for BookDelete {
    async fn new(object: Book, _: &PageCall) -> Result<Self, PageError> {
        Ok(BookDelete { object })
    }
}

/// The URL of the page `page` of a book.
fn url(page: &PageCall, name: &str, object: &Book) -> String {
    let key = zeste::pages::set::key_text(object);
    page.url(&format!("books:{name}"), &[("id", &key)])
}
