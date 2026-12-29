//! A shelf's books: a list made by hand, of the rows the page chooses.

use zeste::api::Match;
use zeste::pages::{Html, ListTemplate, PageCall, PageError};
use zeste::prelude::*;

use crate::Lang;
use crate::books::{BookFilters, BookList};
use crate::models::Book;

/// `GET /rayons/{shelf}`: a category's books, filtered, searched and
/// ordered as the list of them all.
pub async fn shelf(page: PageCall<Lang>) -> Result<Html, PageError> {
    let shelf = page.segment::<String>("shelf")?;
    let books = Query::<Book>::new().filter(Book::category().slug().eq(shelf));
    // ANCHOR: listing
    let list = page
        .listing(books)
        .filters::<BookFilters>()
        .search(Book::title(), Match::UnaccentContains)
        .order("title", Book::title())
        .order("year", Book::year())
        .default_order(&["title"])
        .size(20)
        .rows()
        .await?;
    // ANCHOR_END: listing
    Html::of(BookList::new(list, &page).await?)
}
