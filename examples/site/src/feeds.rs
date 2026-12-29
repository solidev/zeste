//! What the site says of itself to others: an RSS feed of its articles, a
//! sitemap of its books.

use zeste::pages::{Feed, Html, Item, PageCall, PageError, Sitemap, SitemapUrl};
use zeste::prelude::*;
use zeste::translate::tr;

use crate::Lang;
use crate::models::{Article, Book};

/// `GET /feed.xml`: the last articles, in the feed's language.
pub async fn feed(page: PageCall<Lang>) -> Result<Html, PageError> {
    let lang = page.lang();
    let home = page.absolute(&page.url("home", &[]));
    let mut feed = Feed::new(
        tr!(page, "La bibliothèque"),
        &home,
        tr!(page, "Les nouvelles"),
    );
    let newest = Query::<Article>::new()
        .order_by([Article::published().desc()])
        .limit(10);
    for article in page.ctx.db.all(&newest).await? {
        let path = page.url("article", &[("slug", &article.slug(lang))]);
        feed = feed.item(Item {
            link: page.absolute(&path),
            title: article.title(lang).to_owned(),
            description: article.body(lang).to_owned(),
            published: article.published,
        });
    }
    Ok(feed.html())
}

/// `GET /sitemap.xml`: every book's page.
pub async fn sitemap(page: PageCall<Lang>) -> Result<Html, PageError> {
    let books = Query::<Book>::new().order_by([Book::id().asc()]);
    let mut sitemap = Sitemap::new();
    for book in page.ctx.db.all(&books).await? {
        let path = page.url("books:detail", &[("slug", &book.slug)]);
        sitemap = sitemap.url(SitemapUrl {
            loc: page.absolute(&path),
            modified: None,
            alternates: Vec::new(),
        });
    }
    Ok(sitemap.html())
}
