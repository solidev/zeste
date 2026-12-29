//! The compile errors of `#[derive(PageSet)]`, as doctests: a baseline
//! that compiles, then each mistake. Hidden from the documentation;
//! `tests/errors.rs` holds each to its `// error:` comment.
//!
//! ```
//! # use zeste::prelude::*;
//! # use zeste::pages::{DetailTemplate, ListTemplate, Listed, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub slug: String, pub title: String }
//! pub struct BookList(usize);
//! impl std::fmt::Display for BookList {
//!     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{}", self.0) }
//! }
//! impl ListTemplate<Book> for BookList {
//!     async fn new(list: Listed<Book>, _: &PageCall) -> Result<BookList, PageError> {
//!         Ok(BookList(list.rows.len()))
//!     }
//! }
//! #[derive(PageSet)]
//! #[pages(model = Book, path = "livres", lookup = slug, list(template = BookList))]
//! #[rule(anyone)]
//! #[ordering(by(title), default("title"))]
//! pub struct BookPages;
//! ```
//!
//! A page set without a rule:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::prelude::*;
//! # use zeste::pages::{ListTemplate, Listed, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # pub struct BookList;
//! # impl std::fmt::Display for BookList {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl ListTemplate<Book> for BookList {
//! #     async fn new(_: Listed<Book>, _: &PageCall) -> Result<BookList, PageError> { Ok(BookList) }
//! # }
//! #[derive(PageSet)]
//! #[pages(model = Book, path = "livres", list(template = BookList))]
//! pub struct BookPages;
//! // error: a page set says who may read its pages
//! ```
//!
//! A rule naming a page the set does not have:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::prelude::*;
//! # use zeste::pages::{ListTemplate, Listed, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # pub struct BookList;
//! # impl std::fmt::Display for BookList {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl ListTemplate<Book> for BookList {
//! #     async fn new(_: Listed<Book>, _: &PageCall) -> Result<BookList, PageError> { Ok(BookList) }
//! # }
//! #[derive(PageSet)]
//! #[pages(model = Book, path = "livres", list(template = BookList))]
//! #[rule(anyone, actions(list, detail))]
//! pub struct BookPages;
//! // error: the page set has no page `detail`: its pages are list
//! ```
//!
//! A template that does not take what its page gives:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::prelude::*;
//! # use zeste::pages::PageSet;
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! pub struct BookList;
//! impl std::fmt::Display for BookList {
//!     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! }
//! #[derive(PageSet)]
//! #[pages(model = Book, path = "livres", list(template = BookList))]
//! #[rule(anyone)]
//! pub struct BookPages;
//! // error: `BookList` is not a list page's template of `Book`
//! ```
//!
//! An ordering name that is not a column:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::prelude::*;
//! # use zeste::pages::{ListTemplate, Listed, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # pub struct BookList;
//! # impl std::fmt::Display for BookList {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl ListTemplate<Book> for BookList {
//! #     async fn new(_: Listed<Book>, _: &PageCall) -> Result<BookList, PageError> { Ok(BookList) }
//! # }
//! #[derive(PageSet)]
//! #[pages(model = Book, path = "livres", list(template = BookList))]
//! #[rule(anyone)]
//! #[ordering(by(titel))]
//! pub struct BookPages;
//! // error: no associated function or constant named `titel` found for struct `Book`
//! ```
//!
//! Forms without the input that reads them:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::prelude::*;
//! # use zeste::pages::{FormState, FormTemplate, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Model, serde::Serialize)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # pub struct BookForm;
//! # impl std::fmt::Display for BookForm {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl FormTemplate<Book> for BookForm {
//! #     async fn new(_: FormState, _: Option<Book>, _: &PageCall) -> Result<BookForm, PageError> { Ok(BookForm) }
//! # }
//! #[derive(PageSet)]
//! #[pages(model = Book, path = "livres", create(template = BookForm))]
//! #[rule(staff)]
//! pub struct BookPages;
//! // error: a page set's forms read an input
//! ```
//!
//! A path per language on a set without its languages:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::prelude::*;
//! # use zeste::pages::{ListTemplate, Listed, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # pub struct BookList;
//! # impl std::fmt::Display for BookList {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl ListTemplate<Book> for BookList {
//! #     async fn new(_: Listed<Book>, _: &PageCall) -> Result<BookList, PageError> { Ok(BookList) }
//! # }
//! #[derive(PageSet)]
//! #[pages(model = Book, path(Fr = "livres", En = "books"), list(template = BookList))]
//! #[rule(anyone)]
//! pub struct BookPages;
//! // error: a path per language needs the set's languages: `#[pages(lang = Lang, ..)]`
//! ```
//!
//! A language the site does not have:
//!
//! ```compile_fail
//! // features: pages, i18n
//! # use zeste::prelude::*;
//! # use zeste::pages::{ListTemplate, Listed, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # pub struct BookList;
//! # impl std::fmt::Display for BookList {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl ListTemplate<Book, Lang> for BookList {
//! #     async fn new(_: Listed<Book>, _: &PageCall<Lang>) -> Result<BookList, PageError> { Ok(BookList) }
//! # }
//! #[derive(PageSet)]
//! #[pages(model = Book, lang = Lang, path(Fr = "livres", De = "buecher"), list(template = BookList))]
//! #[rule(anyone)]
//! pub struct BookPages;
//! // error: no variant, associated function, or constant named `De` found for enum `Lang`
//! ```
//!
//! `like = R` with a resource of another model:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::prelude::*;
//! # use zeste::pages::{ListTemplate, Listed, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_author")]
//! # pub struct Author { pub id: i64, pub name: String }
//! # #[zeste::serializer(model = Author, fields = all)]
//! # pub struct AuthorOut {}
//! # #[derive(zeste::Resource)]
//! # #[resource(model = Author, path = "authors", out = AuthorOut)]
//! # #[rule(anyone)]
//! # pub struct AuthorResource;
//! # pub struct BookList;
//! # impl std::fmt::Display for BookList {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl ListTemplate<Book> for BookList {
//! #     async fn new(_: Listed<Book>, _: &PageCall) -> Result<BookList, PageError> { Ok(BookList) }
//! # }
//! #[derive(PageSet)]
//! #[pages(model = Book, path = "livres", like = AuthorResource, list(template = BookList))]
//! #[rule(anyone)]
//! pub struct BookPages;
//! // error: `like = R` names a resource of `Author`, not of the page set's model `Book`
//! ```
//!
//! `like = R` and a search of its own:
//!
//! ```compile_fail
//! // features: pages
//! # use zeste::prelude::*;
//! # use zeste::pages::{ListTemplate, Listed, PageCall, PageError, PageSet};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "c_book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # #[zeste::serializer(model = Book, fields = all)]
//! # pub struct BookOut {}
//! # #[derive(zeste::Resource)]
//! # #[resource(model = Book, path = "books", out = BookOut)]
//! # #[rule(anyone)]
//! # pub struct BookResource;
//! # pub struct BookList;
//! # impl std::fmt::Display for BookList {
//! #     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl ListTemplate<Book> for BookList {
//! #     async fn new(_: Listed<Book>, _: &PageCall) -> Result<BookList, PageError> { Ok(BookList) }
//! # }
//! #[derive(PageSet)]
//! #[pages(model = Book, path = "livres", like = BookResource, list(template = BookList))]
//! #[rule(anyone)]
//! #[search(Book::title())]
//! pub struct BookPages;
//! // error: a page set `like = R` takes R's filters, search and ordering
//! ```
