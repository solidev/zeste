//! A message to the librarians: a form of no model, throttled.

use zeste::pages::{Html, PageCall, PageError};
use zeste::translate::tr;

use crate::Lang;
use crate::frame;

/// `POST /contact`: a message, printed on the server's console (another
/// site mails it: `examples/services`).
pub async fn contact(page: PageCall<Lang>) -> Result<Html, PageError> {
    let message = page.form().text("message").to_owned();
    if message.is_empty() {
        let please = tr!(page, "Écrivez votre message.").to_owned();
        return Ok(frame::message(&page, please).await?.status(422));
    }
    println!("to the librarians: {message}");
    frame::message(&page, tr!(page, "Merci.").to_owned()).await
}
