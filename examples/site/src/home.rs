//! The home page, the same for every reader: kept (`Page::cached`). The
//! page of what is not found.

use zeste::pages::{Html, PageCall, PageError};
use zeste::prelude::*;
use zeste::translate::tr;

use crate::Lang;
use crate::frame::{self, Frame};
use crate::models::{Article, Book};

/// The home page.
#[zeste::template("home.html")]
struct Home {
    frame: Frame,
    books: i64,
    /// Each article's title and address.
    news: Vec<(String, String)>,
}

/// `GET /`: how many books, the last articles in the page's language.
pub async fn home(page: PageCall<Lang>) -> Result<Html, PageError> {
    let db = &page.ctx.db;
    let newest = Query::<Article>::new()
        .order_by([Article::published().desc()])
        .limit(3);
    let newest = db.all(&newest).await?;
    let lang = page.lang();
    let news = newest.iter().map(|article| {
        let slug = article.slug(lang);
        // ANCHOR: title
        // The title in the page's language, else in French.
        let title = article.title(lang).to_owned();
        // ANCHOR_END: title
        (title, page.url("article", &[("slug", &slug)]))
    });
    Html::of(Home {
        news: news.collect(),
        books: db.count(&Query::<Book>::new()).await?,
        // Kept with the page: no reader's name in it.
        frame: frame::frame(&page).await?,
    })
}

/// Any address no page has.
pub async fn not_found(page: PageCall<Lang>) -> Result<Html, PageError> {
    let text = tr!(page, "Cette page n'existe pas.").to_owned();
    Ok(frame::message(&page, text).await?.status(404))
}
