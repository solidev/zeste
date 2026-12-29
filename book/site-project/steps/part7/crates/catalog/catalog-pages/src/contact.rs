//! A message to the librarians: a form of no model, throttled.

use zeste::pages::{Html, PageCall, PageError};

/// `POST /contact`: a message, read by hand (`page.form()`).
pub async fn contact(page: PageCall) -> Result<Html, PageError> {
    let form = page.form();
    if form.text("message").is_empty() {
        return Ok(Html::of("<p>Your message, please.</p>")?.status(422));
    }
    // … sent to the librarians.
    Html::of("<p>Thank you.</p>")
}
