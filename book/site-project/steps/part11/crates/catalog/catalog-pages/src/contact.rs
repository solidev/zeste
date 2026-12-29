//! A message to the librarians: a form of no model, throttled.

use crate::Lang;
use zeste::pages::{Html, PageCall, PageError};
use zeste::translate::tr;

/// `POST /contact`: a message, read by hand (`page.form()`).
pub async fn contact(page: PageCall<Lang>) -> Result<Html, PageError> {
    let form = page.form();
    if form.text("message").is_empty() {
        let please = tr!(page, "Your message, please.");
        return Ok(Html::of(format!("<p>{please}</p>"))?.status(422));
    }
    // … sent to the librarians.
    Html::of(format!("<p>{}</p>", tr!(page, "Thank you.")))
}
