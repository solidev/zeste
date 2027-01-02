//! Signing in, and the reader's own page.

use crate::{Lang, Layout};
use zeste::pages::{Html, PageCall, PageError};
use zeste::translate::tr;

// ANCHOR: sign_in
/// The sign-in form: posted to zeste-auth's `/auth/token`, which sets the
/// cookies and sends the reader to `next`, or back here with `failed`.
#[zeste::template("sign_in.html")]
struct SignIn {
    layout: Layout,
    next: String,
    refused: Option<String>,
}

/// `GET /sign-in?next=…`.
pub async fn sign_in(page: PageCall<Lang>) -> Result<Html, PageError> {
    let next = page.query("next").unwrap_or("/").to_owned();
    let refused = page.query("failed").map(|why| match why {
        "throttled" => tr!(page, "Too many attempts: wait a minute.").to_string(),
        "error" => tr!(page, "The site has a problem: try again later.").to_string(),
        _ => tr!(page, "Wrong name or password.").to_string(),
    });
    let layout = Layout::of(&page);
    Html::of(SignIn {
        layout,
        next,
        refused,
    })
}
// ANCHOR_END: sign_in

// ANCHOR: account
/// `GET /account`: the signed-in reader's page (`allow(Who::Authenticated)`).
pub async fn account(page: PageCall<Lang>) -> Result<Html, PageError> {
    let user = page.ctx.user.as_ref().ok_or(PageError::Status(401))?;
    let id = user.id;
    let text = match user.is_staff {
        true => tr!(page, "Signed in as user {id}, a librarian.", id = id),
        false => tr!(page, "Signed in as user {id}, a member.", id = id),
    };
    Html::of(format!("<p>{text}</p>"))
}
// ANCHOR_END: account
