//! The books pages: their list, each one's page, the forms that write
//! them (a page set, `zeste add pages`). Their templates are beside this
//! file; `templates/` holds what every page shares (`base.html`,
//! `fields.html`).

use crate::{Lang, Layout};
use catalog_models::{Author, AuthorId, Book};
use zeste::FilterSet;
use zeste::pages::{
    DetailTemplate, FormState, FormTemplate, Html, ListTemplate, Listed, PageCall, PageError,
    PageSet, own_pages,
};
use zeste::prelude::*;
use zeste::translate::tr;

// ANCHOR: filters
/// What the list can be filtered on: `?available=true`, `?author=2`.
#[derive(Debug, Default, FilterSet)]
#[filterset(model = Book)]
pub struct BookFilters {
    #[filter(path = Book::available())]
    pub available: Option<bool>,
    #[filter(path = Book::author_id(), alias = "author")]
    pub author_id: Option<AuthorId>,
}
// ANCHOR_END: filters

/// What a form writes of a book: generated from the model's columns,
/// as a resource's input.
#[zeste::input(model = Book, fields = all)]
pub struct BookForm;

// ANCHOR: set
/// Everyone may read the books; the staff writes them.
#[derive(PageSet)]
#[pages(
    model = Book,
    lang = Lang,
    path(En = "books", Fr = "livres"),
    name = "books",
    lookup = slug,
    input = BookForm,
    filters = BookFilters,
    list(template = BookList, page_size = 3),
    detail(template = BookDetail),
    create(template = BookEdit),
    update(template = BookEdit),
    delete(template = BookDelete),
    own_pages,
)]
#[rule(staff)]
#[rule(anyone, actions(list, detail))]
#[rule(authenticated, actions(borrow))]
#[search(Book::title())]
#[ordering(by(title, year), default("title"))]
pub struct BookPages;
// ANCHOR_END: set

// ANCHOR: borrow
#[own_pages]
impl BookPages {
    /// `POST /books/{slug}/borrow`: a member takes the book off the
    /// shelves; back to its page.
    #[page(POST, detail, path = "borrow")]
    async fn borrow(page: PageCall<Lang>, book: Book) -> Result<Html, PageError> {
        if book.available {
            let update = Update::<Book>::new()
                .set(Book::available(), false)
                .filter(Book::id().eq(book.id));
            page.ctx.db.execute(&update).await?;
        }
        Ok(Html::redirect(&url(&page, "detail", &book)))
    }
}
// ANCHOR_END: borrow

// ANCHOR: list
/// The list: a line per book, its URL written, in the page's language
/// (its texts are `tr!(self.layout, ..)` in the template).
#[zeste::template("list.html")]
pub struct BookList {
    pub layout: Layout,
    pub list: Listed<Line>,
    pub new: String,
}

/// A book as the list shows it.
pub struct Line {
    pub url: String,
    pub title: String,
    pub year: i32,
}

impl ListTemplate<Book, Lang> for BookList {
    async fn new(list: Listed<Book>, page: &PageCall<Lang>) -> Result<Self, PageError> {
        let list = list.map(|book| Line {
            url: url(page, "detail", &book),
            title: book.title,
            year: book.year,
        });
        let new = page.url("books:create", &[]);
        let layout = Layout::of(page);
        Ok(BookList { layout, list, new })
    }
}
// ANCHOR_END: list

// ANCHOR: detail
/// A book's page: the book, who wrote it, the links to change it.
#[zeste::template("detail.html")]
pub struct BookDetail {
    pub layout: Layout,
    pub book: Book,
    pub author: Author,
    pub author_url: String,
    pub edit: String,
    pub delete: String,
    pub borrow: String,
}

impl DetailTemplate<Book, Lang> for BookDetail {
    async fn new(book: Book, page: &PageCall<Lang>) -> Result<Self, PageError> {
        let query = Query::<Author>::new().filter(Author::id().eq(book.author_id));
        let author = page
            .ctx
            .db
            .first(&query)
            .await?
            .ok_or(PageError::NotFound)?;
        let author_url = page.url("authors:detail", &[("slug", &author.slug)]);
        let (edit, delete) = (url(page, "update", &book), url(page, "delete", &book));
        let borrow = url(page, "borrow", &book);
        Ok(BookDetail {
            layout: Layout::of(page),
            book,
            author,
            author_url,
            edit,
            delete,
            borrow,
        })
    }
}
// ANCHOR_END: detail

/// The form that creates a book, or changes one.
#[zeste::template("form.html")]
pub struct BookEdit {
    pub layout: Layout,
    pub form: FormState,
    /// The authors to choose among: (key, name).
    pub authors: Vec<(String, String)>,
}

impl FormTemplate<Book, Lang> for BookEdit {
    async fn new(
        form: FormState,
        _: Option<Book>,
        page: &PageCall<Lang>,
    ) -> Result<Self, PageError> {
        // Every author, by name: a library has some hundreds.
        let authors = page
            .ctx
            .db
            .all(&Query::<Author>::new().order_by([Author::name().asc()]))
            .await?;
        let authors = authors
            .into_iter()
            .map(|a| (zeste::pages::set::key_text(&a), a.name))
            .collect();
        Ok(BookEdit {
            layout: Layout::of(page),
            form,
            authors,
        })
    }
}

/// The page that asks to confirm a deletion.
#[zeste::template("delete.html")]
pub struct BookDelete {
    pub layout: Layout,
    pub book: Book,
}

impl DetailTemplate<Book, Lang> for BookDelete {
    async fn new(book: Book, page: &PageCall<Lang>) -> Result<Self, PageError> {
        let layout = Layout::of(page);
        Ok(BookDelete { layout, book })
    }
}

/// The URL of the page `name` of a book: by its slug.
fn url(page: &PageCall<Lang>, name: &str, book: &Book) -> String {
    page.url(&format!("books:{name}"), &[("slug", &book.slug)])
}
