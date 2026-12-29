//! The home page: what the library has, and its newest books. The same
//! for every reader: kept (`Page::cached`), its tables found by
//! themselves.

use crate::{Lang, Layout};
use catalog_models::Book;
use zeste::pages::{Html, PageCall, PageError};
use zeste::prelude::*;
use zeste::translate::tr;

/// The home page's template: `home.html`, beside this file, its texts in the
/// page's language (`tr!(self.layout, ..)`).
#[zeste::template("home.html")]
struct HomePage {
    layout: Layout,
    books: i64,
    lent: i64,
    newest: Vec<(String, String)>,
}

// ANCHOR: home
/// `GET /`: how many books, how many lent, the three newest.
pub async fn home(page: PageCall<Lang>) -> Result<Html, PageError> {
    let db = &page.ctx.db;
    let books = db.count(&Query::<Book>::new()).await?;
    let lent = db
        .count(&Query::<Book>::new().filter(Book::available().eq(false)))
        .await?;
    let query = Query::<Book>::new()
        .order_by([Book::added().desc()])
        .limit(3);
    let newest = db
        .all(&query)
        .await?
        .into_iter()
        .map(|b| (b.title, page.url("books:detail", &[("slug", &b.slug)])))
        .collect();
    Html::of(HomePage {
        layout: Layout::of(&page),
        books,
        lent,
        newest,
    })
}
// ANCHOR_END: home
