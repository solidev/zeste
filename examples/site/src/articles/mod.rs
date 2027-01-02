//! An article's page: a function, its address in each language.

use zeste::pages::{Html, PageCall, PageError, page};
use zeste::prelude::*;
use zeste::table::CellView;
use zeste::translate::tr;

use crate::Lang;
use crate::frame::{self, Frame};
use crate::models::Article;

/// The page of an article.
#[zeste::template("article.html")]
struct ArticlePage {
    frame: Frame,
    title: String,
    body: String,
    /// Its tables, in HTML.
    tables: Vec<String>,
    /// The article is not translated in the page's language: in French.
    untranslated: bool,
}

// ANCHOR: page
/// An article's page.
#[page(
    GET,
    path(Fr = "article/{slug}", En = "article/{slug}", Es = "articulo/{slug}")
)]
pub async fn article(page: PageCall<Lang>, slug: String) -> Result<Html, PageError> {
    let lang = page.lang();
    // ANCHOR: by-slug
    // The slug in that language, else in French: COALESCE(slug_en, slug_fr).
    let query = Query::<Article>::new().filter(Article::i18n().slug(lang).eq(slug));
    // ANCHOR_END: by-slug
    let found = page.ctx.db.first(&query).await?;
    let article = found.ok_or(PageError::NotFound)?;
    let tables = article.tables.values();
    Html::of(ArticlePage {
        frame: frame::frame(&page).await?,
        title: article.title(lang).to_owned(), // in that language, else in French
        body: article.body(lang).to_owned(),
        tables: tables.map(|table| table.html_with(lang, cell)).collect(),
        untranslated: article.title_only(lang).is_none(), // in that language, or None
    })
}
// ANCHOR_END: page

// ANCHOR: cell
/// A cell's HTML: an address is a link, anything else a text. What this
/// answers is written as it is, so the text is escaped here.
fn cell(cell: CellView<'_, Lang>) -> String {
    let text = cell.escaped();
    match cell.text.starts_with("https://") {
        true => format!("<a href=\"{text}\">{text}</a>"),
        false => text.into_owned(),
    }
}
// ANCHOR_END: cell
