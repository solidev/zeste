//! A page set's pages mounted on a site ([`Pages::set`]): each a page of
//! its own, named `<set>:list`, `<set>:detail`, answered by the helpers a
//! function page calls.

use super::super::call::PageCall;
use super::super::html::{Html, PageError};
use super::super::page::Page;
use super::super::site::Pages;
use super::own::join;
use super::{DetailTemplate, ListTemplate, PageSet, SetPath, forms};

impl<L: crate::SiteLanguage> Pages<L> {
    /// The pages of the set `S` (`#[derive(PageSet)]`): its list at its
    /// path, its detail below it, named `<name>:list`, `<name>:detail`.
    pub fn set<S: PageSet<Lang = L>>(mut self) -> Pages<L> {
        if S::LIST {
            let page = at::<S>(Page::get(name_of::<S>("list")), &[]);
            self = self.page(guarded::<S, L>(page, "list").to(list::<S>));
        }
        if S::DETAIL {
            let page = at::<S>(Page::get(name_of::<S>("detail")), &[ONE]);
            self = self.page(guarded::<S, L>(page, "detail").to(detail_page::<S>));
        }
        if S::CREATE {
            self = self.form_pair::<S, _, _, _, _>(
                &[Below::Path(SetPath::Create)],
                "create",
                forms::create_form::<S>,
                forms::create::<S>,
            );
        }
        if S::UPDATE {
            self = self.form_pair::<S, _, _, _, _>(
                &[ONE, Below::Path(SetPath::Update)],
                "update",
                forms::update_form::<S>,
                forms::update::<S>,
            );
        }
        if S::DELETE {
            self = self.form_pair::<S, _, _, _, _>(
                &[ONE, Below::Path(SetPath::Delete)],
                "delete",
                forms::delete_form::<S>,
                forms::delete::<S>,
            );
        }
        self = S::own(self);
        self.rule_problems::<S>();
        self
    }
}

impl<L: crate::SiteLanguage> Pages<L> {
    /// A form's two pages at `at`: `<set>:<name>` shows it, and
    /// `<set>:<name>_sent` is posted to; both read by whom `name`'s rules
    /// say.
    fn form_pair<S, G, GF, P, PF>(self, below: &[Below], name: &str, get: G, post: P) -> Pages<L>
    where
        S: PageSet<Lang = L>,
        G: Fn(PageCall<L>) -> GF + Send + Sync + 'static,
        GF: std::future::Future<Output = Result<Html, PageError>> + Send + 'static,
        P: Fn(PageCall<L>) -> PF + Send + Sync + 'static,
        PF: std::future::Future<Output = Result<Html, PageError>> + Send + 'static,
    {
        let shown = at::<S>(Page::get(name_of::<S>(name)), below);
        let sent = at::<S>(Page::post(name_of::<S>(&format!("{name}_sent"))), below);
        self.page(guarded::<S, L>(shown, name).to(get))
            .page(guarded::<S, L>(sent, name).to(post))
    }
}

/// A part of a set's page's path below the set's own.
pub(super) enum Below {
    /// The object's segment (`{slug}`).
    One,
    /// One of the set's paths in the page's language (`edit`).
    Path(SetPath),
    /// The same in every language (an own page's `borrow`).
    Fixed(String),
}

/// An object's segment, below the set's path.
pub(super) const ONE: Below = Below::One;

/// `page` with its path in each language: the set's own, then `below`;
/// none in a language where one of them has none (the master's is then
/// served there, `Pages::page`).
pub(super) fn at<S: PageSet>(mut page: Page<S::Lang>, below: &[Below]) -> Page<S::Lang> {
    for lang in <S::Lang as crate::SiteLanguage>::ALL {
        let mut path = S::path(SetPath::Own, *lang).map(str::to_owned);
        for part in below {
            let next = match part {
                Below::One => Some(format!("{{{}}}", S::LOOKUP)),
                Below::Path(which) => S::path(*which, *lang).map(str::to_owned),
                Below::Fixed(text) => Some(text.clone()),
            };
            path = path.zip(next).map(|(base, next)| join(&base, &next));
        }
        if let Some(path) = path {
            page = page.path(*lang, &path);
        }
    }
    page
}

/// The name of the set's page `page`: `books:list`.
pub(super) fn name_of<S: PageSet>(page: &str) -> &'static str {
    Box::leak(format!("{}:{page}", S::NAME).into_boxed_str())
}

/// `page` with its rules and its keeping.
pub(super) fn guarded<S: PageSet, L: crate::SiteLanguage>(
    mut page: Page<L>,
    name: &str,
) -> Page<L> {
    let allowed = S::allowed(name);
    if allowed.is_empty() {
        page = page.allow(zeste::api::Who::Group(&[]));
    }
    for who in allowed {
        page = page.allow(who);
    }
    match S::CACHED {
        Some(ttl) => page.cached(ttl),
        None => page,
    }
}

/// The list page: the set's rows, filtered, searched, ordered, a page of
/// them.
async fn list<S: PageSet>(page: PageCall<S::Lang>) -> Result<Html, PageError> {
    let listed = page
        .listing(S::query(&page.ctx))
        .filters::<S::Filters>()
        .search_fields(S::search())
        .ordering(S::ordering())
        .size(S::PAGE_SIZE)
        .walk(S::WALK)
        .rows()
        .await?;
    Html::of(S::List::new(listed, &page).await?)
}

/// The detail page: the object its path names, among the set's rows.
async fn detail_page<S: PageSet>(page: PageCall<S::Lang>) -> Result<Html, PageError> {
    let object = object::<S>(&page).await?;
    Html::of(S::Detail::new(object, &page).await?)
}

/// The object the page's path names; the 404 page without it.
pub(super) async fn object<S: PageSet>(page: &PageCall<S::Lang>) -> Result<S::Model, PageError> {
    let value: String = page.segment(S::LOOKUP)?;
    let query = S::query(&page.ctx).filter(S::lookup(&value)?).limit(1);
    page.ctx.db.first(&query).await?.ok_or(PageError::NotFound)
}
