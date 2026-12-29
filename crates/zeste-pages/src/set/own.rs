//! A page set's own pages (`#[own_pages] impl`): a page of the set
//! written as a function, below its path or below an object's, named by
//! the set (`books:borrow`) and read by whom its rules say.

use std::future::Future;

use super::super::call::PageCall;
use super::super::html::{Html, PageError};
use super::super::page::Page;
use super::super::site::Pages;
use super::PageSet;
use super::serve::{Below, ONE};

/// What `#[own_pages]` writes: the set's own pages.
pub trait OwnPages: PageSet {
    /// Their names, what the set's rules may name.
    const NAMES: &'static [&'static str];
    /// Adds them to `pages`.
    fn own_pages(pages: Pages<Self::Lang>) -> Pages<Self::Lang>;
}

/// A page of the set at `path` below its own: `handler(page)`.
pub fn own_page<S, F, Fut>(post: bool, name: &str, path: &str, handler: F) -> Page<S::Lang>
where
    S: PageSet,
    F: Fn(PageCall<S::Lang>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<Html, PageError>> + Send + 'static,
{
    let below = [Below::Fixed(path.to_owned())];
    let page = super::serve::at::<S>(new_page::<S>(post, name), &below);
    super::serve::guarded::<S, S::Lang>(page, name).to(handler)
}

/// A page of the set at `path` below an object's: `handler(page,
/// object)`, the 404 page without the object.
pub fn own_detail_page<S, F, Fut>(post: bool, name: &str, path: &str, handler: F) -> Page<S::Lang>
where
    S: PageSet,
    F: Fn(PageCall<S::Lang>, S::Model) -> Fut + Send + Sync + Clone + 'static,
    Fut: Future<Output = Result<Html, PageError>> + Send + 'static,
{
    let below = [ONE, Below::Fixed(path.to_owned())];
    let page = super::serve::at::<S>(new_page::<S>(post, name), &below);
    super::serve::guarded::<S, S::Lang>(page, name).to(move |page: PageCall<S::Lang>| {
        let handler = handler.clone();
        async move {
            let object = super::serve::object::<S>(&page).await?;
            handler(page, object).await
        }
    })
}

/// The page named `<set>:<name>`, read or posted to.
fn new_page<S: PageSet>(post: bool, name: &str) -> Page<S::Lang> {
    let name = super::serve::name_of::<S>(name);
    match post {
        true => Page::post(name),
        false => Page::get(name),
    }
}

/// `base/path`, `base` alone for an empty path.
pub(super) fn join(base: &str, path: &str) -> String {
    let (base, path) = (base.trim_matches('/'), path.trim_matches('/'));
    match path.is_empty() {
        true => base.to_owned(),
        false => format!("{base}/{path}"),
    }
}
