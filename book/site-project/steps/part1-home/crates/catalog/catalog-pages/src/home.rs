//! The home page: what the library has.

use catalog_models::Book;
use zeste::pages::{Html, PageCall, PageError};
use zeste::prelude::*;

/// The home page's template: `home.html`, beside this file.
#[zeste::template("home.html")]
struct HomePage {
    books: i64,
}

/// `GET /`: how many books the library has.
pub async fn home(page: PageCall) -> Result<Html, PageError> {
    let books = page.ctx.db.count(&Query::<Book>::new()).await?;
    Html::of(HomePage { books })
}
