//! Signing in, and the reader's own page.

use zeste::pages::{Html, PageCall, PageError};

// ANCHOR: sign_in
/// The sign-in form: posted to zeste-auth's `/auth/token`, which sets the
/// cookies and sends the reader to `next`, or back here with `failed`.
#[zeste::template("sign_in.html")]
struct SignIn {
    next: String,
    failed: bool,
}

/// `GET /sign-in?next=…`.
pub async fn sign_in(page: PageCall) -> Result<Html, PageError> {
    let next = page.query("next").unwrap_or("/").to_owned();
    let failed = page.query("failed").is_some();
    Html::of(SignIn { next, failed })
}
// ANCHOR_END: sign_in

// ANCHOR: account
/// `GET /account`: the signed-in reader's page (`allow(Who::Authenticated)`).
pub async fn account(page: PageCall) -> Result<Html, PageError> {
    let user = page.ctx.user.as_ref().ok_or(PageError::Status(401))?;
    let role = if user.is_staff { "a librarian" } else { "a member" };
    Html::of(format!("<p>Signed in as user {}, {role}.</p>", user.id))
}
// ANCHOR_END: account
