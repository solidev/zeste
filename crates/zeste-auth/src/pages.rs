//! Signing up from a page's own form (feature `pages`): [`sign_up`], what
//! `POST {prefix}/register` does, a refusal being the form again.

use std::sync::Arc;

use serde_json::Value;
use zeste::api::{ApiError, BoxFuture, Ctx, Msg};
use zeste::pages::{PageCall, PageError, SiteLanguage, Written};
use zeste::query::UserKey;

use crate::routes::signup::Refused;
use crate::{AuthUser, Routes};

/// Signs up by the form posted to the page: the application's input of
/// [`Auth::registration`](crate::Auth::registration) and a `password`. The
/// new account's key, its mail sent; or the form refused, each value typed
/// but the password, with each field's errors in the page's language.
///
/// Too many attempts is an error of no field
/// ([`FormState::non_field_errors`](zeste::pages::FormState::non_field_errors)).
/// An application without a registration is a failure: the 500 page.
///
/// ```ignore
/// # // from: sample/tests/auth_signup/page.rs#posted
/// async fn sign_up(page: PageCall) -> Result<Html, PageError> {
///     match zeste_auth::pages::sign_up(&page).await? {
///         Ok(_) => Ok(Html::redirect("/check-your-mail").status(303)),
///         Err(form) => Ok(Html::of(SignUpPage { form })?.status(422)),
///     }
/// }
/// ```
pub async fn sign_up<L: SiteLanguage>(page: &PageCall<L>) -> Written<UserKey> {
    let service = page.ctx.service::<SignUps>().cloned().ok_or_else(|| {
        PageError::Internal(
            "a page signs up, and the application has no zeste_auth::Auth with \
             `.registration::<In>()`"
                .to_owned(),
        )
    })?;
    let body = zeste::api::form_body::form_body(page.form().fields());
    let lang = crate::lang::like(page);
    let signed = (service.0)(page.ctx.reading_a_form(), body);
    let signed = match crate::lang::scope(lang, signed).await {
        Ok(user) => Ok(user),
        Err(Refused::Error(error)) => Err(error),
        Err(Refused::Limited(verdict)) => Err(ApiError::field_unchecked(
            "non_field_errors",
            Msg::Throttled {
                n: verdict.retry_after.unwrap_or(1),
            },
        )),
    };
    let signed = page.written(signed)?;
    // A page never sends a password back.
    Ok(signed.map_err(|form| form.with("password", "")))
}

/// What signs up, the plugin's service: the user model typed away.
#[derive(Clone)]
#[allow(clippy::type_complexity)]
pub(crate) struct SignUps(
    Arc<dyn Fn(Ctx, Value) -> BoxFuture<'static, Result<UserKey, Refused>> + Send + Sync>,
);

impl SignUps {
    /// The sign-ups of `routes`.
    pub(crate) fn of<U: AuthUser>(routes: Arc<Routes<U>>) -> SignUps {
        SignUps(Arc::new(move |ctx, body| {
            let routes = routes.clone();
            Box::pin(async move { routes.sign_up(ctx, body).await })
        }))
    }
}
