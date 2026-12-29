//! Who may read a page, and how often: a page's rules
//! ([`Page::allow`], as a resource's `#[rule]`) and its throttle
//! ([`Page::throttle`]), checked before its handler and before its kept
//! copy. An anonymous reader refused is sent to the site's sign-in page
//! when it has one ([`Pages::sign_in`]); a signed-in one gets the 403
//! page; one who asked too often, the 429 page.

use super::call::PageCall;
use super::html::{Html, PageError};
use super::lang::SiteLanguage;
use super::page::Page;
use super::routing::encode;
use super::site::Pages;
use zeste::api::{AppState, Rate, Who};

impl<L: SiteLanguage> Page<L> {
    /// Lets `who` read the page: `Who::Authenticated`, `Who::Staff`,
    /// `Who::Superuser`, `Who::Group(&["librarians"])`. Several: any of
    /// them lets in. None: everyone may.
    pub fn allow(mut self, who: Who) -> Page<L> {
        self.allow.push(who);
        self
    }

    /// At most `rate` requests (`"5/hour"`, `"20/10minutes"`) per user,
    /// or per address for the anonymous: a contact form. A rate that does
    /// not read is said by `zeste check`. Counted whether the application
    /// throttles its API or not.
    pub fn throttle(mut self, rate: &str) -> Page<L> {
        self.throttle = Some(Rate::parse(rate));
        self
    }

    /// Who may read it, as `zeste routes` says it: `""` for everyone.
    pub(super) fn allowed_to(&self) -> String {
        let names: Vec<String> = self.allow.iter().map(who_name).collect();
        names.join(" or ")
    }
}

/// A rule's `who`, in words.
fn who_name(who: &Who) -> String {
    match who {
        Who::Anyone => "anyone".into(),
        Who::Authenticated => "signed in".into(),
        Who::Staff => "staff".into(),
        Who::Superuser => "superusers".into(),
        Who::Group([]) => "nobody".into(),
        Who::Group(groups) => format!("group {}", groups.join(", ")),
    }
}

/// Why `call` may not read `page`, if it may not: a redirection to the
/// sign-in page, or the error page to answer.
pub(super) async fn refusal<L: SiteLanguage>(
    site: &Pages<L>,
    page: &Page<L>,
    call: &PageCall<L>,
    state: &AppState,
) -> Option<Result<Html, PageError>> {
    let user = call.ctx.user.as_ref();
    if !page.allow.is_empty() && !page.allow.iter().any(|who| who.accepts(user)) {
        return Some(match (user, site.sign_in) {
            (None, Some(sign_in)) => Ok(sign_in_redirect(call, sign_in)),
            (None, None) => Err(PageError::Status(401)),
            (Some(_), _) => Err(PageError::Status(403)),
        });
    }
    let Some(Ok(rate)) = page.throttle else {
        return None;
    };
    let who = match (user, state.client_address(&call.request)) {
        (Some(user), _) => format!("u:{}", user.id),
        (None, Some(address)) => format!("a:{address}"),
        (None, None) => "a:unknown".to_owned(),
    };
    let key = format!("page:{}:{who}", page.name);
    let verdict = state.throttling()?.count(&key, rate).await?;
    verdict.refused().then_some(Err(PageError::Status(429)))
}

/// To the sign-in page, the path asked for in `next`, as Django's
/// `login_required` sends it.
fn sign_in_redirect<L: SiteLanguage>(call: &PageCall<L>, sign_in: &str) -> Html {
    let mut next = call.request.path.clone();
    if !call.request.query.is_empty() {
        next = format!("{next}?{}", call.request.query);
    }
    let url = call.url(sign_in, &[]);
    Html::redirect(&format!("{url}?next={}", encode(&next)))
}
