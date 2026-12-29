//! [`Common`]: what every page of a site shows beside its own (its menu,
//! the signed-in user's name, a basket's count), made once per request,
//! as Django's context processors give every template: but typed, and
//! asked for by the page that shows it (`page.common::<Frame>()`), so a
//! template cannot read what no page made.

use std::any::{Any, TypeId};
use std::future::Future;
use std::sync::{Arc, Mutex};

use super::call::PageCall;
use super::html::PageError;
use super::lang::{OneLanguage, SiteLanguage};

/// What every page shares: written once, made at most once per request
/// ([`PageCall::common`]).
///
/// ```ignore
/// # // from: examples/site/src/frame.rs#common
/// /// The site's frame: its menu, whether the reader is signed in. A template
/// /// writes its texts in the frame's language, `tr!(self.frame, ..)`.
/// #[derive(Clone, HasLanguage)]
/// pub struct Frame {
///     pub lang: Lang,
///     pub menu: Fragment,
///     pub signed_in: bool,
/// }
///
/// impl Common<Lang> for Frame {
///     async fn make(page: &PageCall<Lang>) -> Result<Frame, PageError> {
///         Ok(Frame {
///             lang: page.lang(),
///             menu: menu(page).await?,
///             signed_in: page.ctx.user.is_some(),
///         })
///     }
/// }
/// ```
pub trait Common<L: SiteLanguage = OneLanguage>: Sized + Send + Sync + 'static {
    /// Makes it for a page.
    fn make(page: &PageCall<L>) -> impl Future<Output = Result<Self, PageError>> + Send;
}

/// What a request made of its [`Common`]s, by type.
pub(super) type Made = Arc<Mutex<Vec<(TypeId, Arc<dyn Any + Send + Sync>)>>>;

impl<L: SiteLanguage> PageCall<L> {
    /// The request's `C`: made by [`Common::make`] the first time a page,
    /// a fragment or a template's constructor asks, then the same.
    pub async fn common<C: Common<L>>(&self) -> Result<Arc<C>, PageError> {
        if let Some(made) = self.made::<C>() {
            return Ok(made);
        }
        let made = Arc::new(C::make(self).await?);
        let mut all = self.commons.lock().unwrap_or_else(|e| e.into_inner());
        all.push((TypeId::of::<C>(), made.clone()));
        Ok(made)
    }

    /// The `C` this request already made.
    fn made<C: Common<L>>(&self) -> Option<Arc<C>> {
        let all = self.commons.lock().unwrap_or_else(|e| e.into_inner());
        let (_, made) = all.iter().find(|(id, _)| *id == TypeId::of::<C>())?;
        made.clone().downcast::<C>().ok()
    }
}
