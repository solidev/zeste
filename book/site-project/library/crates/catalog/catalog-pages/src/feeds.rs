//! What the site says of itself to others: an RSS feed of the newest
//! books, a sitemap of every book's page.

use crate::Lang;
use catalog_models::Book;
use zeste::pages::{Feed, Html, Item, PageCall, PageError, Sitemap, SitemapUrl};
use zeste::prelude::*;

// ANCHOR: feed
/// `GET /feed.xml`: the five newest books.
pub async fn feed(page: PageCall<Lang>) -> Result<Html, PageError> {
    let query = Query::<Book>::new()
        .order_by([Book::added().desc()])
        .limit(5);
    let mut feed = Feed::new(
        "The library",
        &page.absolute(&page.url("home", &[])),
        "New on the shelves",
    );
    for book in page.ctx.db.all(&query).await? {
        feed = feed.item(Item {
            link: page.absolute(&page.url("books:detail", &[("slug", &book.slug)])),
            description: format!("{}, {}", book.title, book.year),
            title: book.title,
            published: book.added,
        });
    }
    Ok(feed.html())
}
// ANCHOR_END: feed

/// `GET /sitemap.xml`: every book's page.
pub async fn sitemap(page: PageCall<Lang>) -> Result<Html, PageError> {
    let books = page
        .ctx
        .db
        .all(&Query::<Book>::new().order_by([Book::id().asc()]))
        .await?;
    let mut sitemap = Sitemap::new();
    for book in books {
        sitemap = sitemap.url(SitemapUrl {
            loc: page.absolute(&page.url("books:detail", &[("slug", &book.slug)])),
            modified: Some(book.added),
            alternates: Vec::new(),
        });
    }
    Ok(sitemap.html())
}
