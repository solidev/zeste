//! What a page set's templates implement: each is given what its page
//! read (a list, an object) and the page's call, to add what it shows
//! besides (Django's `get_context_data`): another query, a fragment, the
//! site's [`Common`](super::super::Common) frame.

use std::fmt;
use std::future::Future;

use super::super::call::PageCall;
use super::super::form_state::FormState;
use super::super::html::PageError;
use super::super::lang::{OneLanguage, SiteLanguage};
use super::super::listed::Listed;

/// The template of a set's list page.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a list page's template of `{M}`",
    note = "implement `ListTemplate<{M}>` for it: `async fn new(list: Listed<{M}>, page: &PageCall) -> Result<Self, PageError>`"
)]
pub trait ListTemplate<M, L: SiteLanguage = OneLanguage>: fmt::Display + Sized + Send {
    /// The template of `list`: its lines made, what else it shows read.
    fn new(
        list: Listed<M>,
        page: &PageCall<L>,
    ) -> impl Future<Output = Result<Self, PageError>> + Send;
}

/// The template of a set's detail page.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a detail page's template of `{M}`",
    note = "implement `DetailTemplate<{M}>` for it: `async fn new(object: {M}, page: &PageCall) -> Result<Self, PageError>`"
)]
pub trait DetailTemplate<M, L: SiteLanguage = OneLanguage>: fmt::Display + Sized + Send {
    /// The template of `object`.
    fn new(object: M, page: &PageCall<L>) -> impl Future<Output = Result<Self, PageError>> + Send;
}

/// The template of a set's create and update forms.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a form page's template of `{M}`",
    note = "implement `FormTemplate<{M}>` for it: `async fn new(form: FormState, object: Option<{M}>, page: &PageCall) -> Result<Self, PageError>`"
)]
pub trait FormTemplate<M, L: SiteLanguage = OneLanguage>: fmt::Display + Sized + Send {
    /// The template of `form`: a creation's (`object` none) or a change's.
    fn new(
        form: FormState,
        object: Option<M>,
        page: &PageCall<L>,
    ) -> impl Future<Output = Result<Self, PageError>> + Send;
}

/// The template of a page a set does not have: never made.
pub enum NoPage {}

impl fmt::Display for NoPage {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {}
    }
}

impl<M: Send, L: SiteLanguage> ListTemplate<M, L> for NoPage {
    async fn new(_: Listed<M>, _: &PageCall<L>) -> Result<NoPage, PageError> {
        Err(PageError::NotFound)
    }
}

impl<M: Send, L: SiteLanguage> DetailTemplate<M, L> for NoPage {
    async fn new(_: M, _: &PageCall<L>) -> Result<NoPage, PageError> {
        Err(PageError::NotFound)
    }
}

impl<M: Send, L: SiteLanguage> FormTemplate<M, L> for NoPage {
    async fn new(_: FormState, _: Option<M>, _: &PageCall<L>) -> Result<NoPage, PageError> {
        Err(PageError::NotFound)
    }
}
