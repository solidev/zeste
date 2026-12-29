//! Signing in.

use zeste::pages::{Html, PageCall, PageError};
use zeste::translate::tr;

use crate::Lang;
use crate::frame::{self, Frame};

/// The sign-in form: posted to zeste-auth's `/auth/token`, which sets the
/// cookies and sends the reader to `next`, or back here with `failed`.
#[zeste::template("sign_in.html")]
struct SignIn {
    frame: Frame,
    next: String,
    failed: bool,
}

/// `GET /compte?next=…`.
pub async fn sign_in(page: PageCall<Lang>) -> Result<Html, PageError> {
    Html::of(SignIn {
        frame: frame::frame(&page).await?,
        next: page.query("next").unwrap_or("/").to_owned(),
        failed: page.query("failed").is_some(),
    })
}
