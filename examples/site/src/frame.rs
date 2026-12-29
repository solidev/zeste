//! What every page shows beside its own.

use std::time::Duration;

use zeste::cache::By;
use zeste::pages::{Common, Fragment, Html, PageCall, PageError};
use zeste::prelude::*;
use zeste::translate::{HasLanguage, tr};

use crate::Lang;
use crate::models::Category;

// ANCHOR: common
/// The site's frame: its menu, whether the reader is signed in. A template
/// writes its texts in the frame's language, `tr!(self.frame, ..)`.
#[derive(Clone, HasLanguage)]
pub struct Frame {
    pub lang: Lang,
    pub menu: Fragment,
    pub signed_in: bool,
}

impl Common<Lang> for Frame {
    async fn make(page: &PageCall<Lang>) -> Result<Frame, PageError> {
        Ok(Frame {
            lang: page.lang(),
            menu: menu(page).await?,
            signed_in: page.ctx.user.is_some(),
        })
    }
}
// ANCHOR_END: common

/// The menu: a line per shelf.
#[zeste::template("menu.html")]
struct Menu {
    home: String,
    shelves: Vec<(String, String)>,
}

/// The menu, the same on every page of a language: kept ten minutes, or
/// until a category changes.
// ANCHOR: fragment
async fn menu(page: &PageCall<Lang>) -> Result<Fragment, PageError> {
    page.fragment("menu", Duration::from_secs(600))
        .everywhere()
        .by(By::Everyone)
        .reads(&[Category::TABLE])
        .html(async || {
            Ok(Menu {
                home: page.url("home", &[]),
                shelves: shelves(page).await?,
            })
        })
        .await
}
// ANCHOR_END: fragment

/// Each shelf's name and address.
async fn shelves(page: &PageCall<Lang>) -> Result<Vec<(String, String)>, PageError> {
    let query = Query::<Category>::new().order_by([Category::name().asc()]);
    let categories = page.ctx.db.all(&query).await?;
    Ok(categories
        .into_iter()
        .map(|c| (c.name, page.url("shelves", &[("shelf", &c.slug)])))
        .collect())
}

/// A page of one line, in the frame.
#[zeste::template("message.html")]
struct Message {
    frame: Frame,
    text: String,
}

/// A page that says `text`.
pub async fn message(page: &PageCall<Lang>, text: String) -> Result<Html, PageError> {
    let frame = frame(page).await?;
    Html::of(Message { frame, text })
}

/// The request's frame, for a page's template.
pub async fn frame(page: &PageCall<Lang>) -> Result<Frame, PageError> {
    Ok(page.common::<Frame>().await?.as_ref().clone())
}
