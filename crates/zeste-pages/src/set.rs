//! [`PageSet`]: the pages of a model declared as a resource is
//! (`#[derive(PageSet)]`): its list and its detail, with the same rules,
//! search, ordering and filterset as a resource's. What the derive writes
//! is an impl of this trait; [`Pages::set`](super::Pages::set) mounts its
//! pages, each a function page built of the same helpers a page written
//! by hand calls (`page.listing(..)`, `page.object(..)`): a page set can
//! do nothing a function cannot.

mod forms;
mod own;
mod serve;
mod templates;

use std::time::Duration;

use zeste::query::{Cond, Keyed, Model, Query};

use super::html::PageError;
use super::lang::SiteLanguage;
use zeste::api::ordering::Ordering;
use zeste::api::{Ctx, FilterSet, SearchField, Who};
use zeste::db::{FromPartialRow, FromRow};

pub use own::{OwnPages, own_detail_page, own_page};
pub use templates::{DetailTemplate, FormTemplate, ListTemplate, NoPage};

use super::form_state::FormState;
use super::writes::PageModel;
use zeste::api::input::Input;

/// The pages of a model: what `#[derive(PageSet)]` writes.
pub trait PageSet: Sized + 'static {
    /// The site's languages (`OneLanguage` for a site in one).
    type Lang: SiteLanguage;
    /// The model its pages show.
    type Model: Model + Keyed + PageModel + FromRow + FromPartialRow + 'static;
    /// The filters of its list (`()` for none).
    type Filters: FilterSet<Self::Model> + 'static;
    /// The template of its list ([`NoPage`] when it has none).
    type List: ListTemplate<Self::Model, Self::Lang>;
    /// The template of its detail ([`NoPage`] when it has none).
    type Detail: DetailTemplate<Self::Model, Self::Lang>;
    /// What its forms read (`NoInput` without them).
    type Input: Input<Model = Self::Model>;
    /// The template of its create and update forms ([`NoPage`] without).
    type Form: FormTemplate<Self::Model, Self::Lang>;
    /// The template of its delete page, which asks to confirm
    /// ([`NoPage`] without).
    type Delete: DetailTemplate<Self::Model, Self::Lang>;

    /// The prefix of its pages' names: `books` names `books:list`.
    const NAME: &'static str;
    /// The segment its detail's path names an object by: `slug`, `id`.
    const LOOKUP: &'static str;
    /// Whether it has a list page.
    const LIST: bool;
    /// Whether it has a detail page.
    const DETAIL: bool;
    /// Whether it has a create page.
    const CREATE: bool = false;
    /// Whether it has an update page.
    const UPDATE: bool = false;
    /// Whether it has a delete page.
    const DELETE: bool = false;
    /// The pages its rules name (what `zeste check` holds to its pages,
    /// those of its `#[own_pages]` block among them).
    const RULE_PAGES: &'static [&'static str] = &[];
    /// How many rows a page of its list holds.
    const PAGE_SIZE: u64 = 20;
    /// How long a page of its list may be looked for along the index of
    /// its order: its `like` resource's `walk`.
    const WALK: Option<Duration> = None;
    /// Its pages kept this long, the same for everyone (`cached(600)`).
    const CACHED: Option<Duration> = None;

    /// Its path `which` in `lang` (`#[pages(path(En = "books", Fr =
    /// "livres"))]`): its own (`livres` serves `/livres` and
    /// `/livres/{slug}`), or a form's below it (`nouveau`) or below an
    /// object's (`modifier`). `None` in a language the set names no path
    /// in: the page is served at the master's there, which `zeste check`
    /// warns of.
    fn path(which: SetPath, lang: Self::Lang) -> Option<&'static str>;

    /// The condition on the object `value` names (its lookup column's
    /// value, or its key): a value that does not parse is the 404 page.
    fn lookup(value: &str) -> Result<Cond, PageError> {
        by_key::<Self::Model>(value)
    }

    /// The value an object's URL names it by: its lookup column's, or its
    /// key (with its prefix).
    fn lookup_value(object: &Self::Model) -> String {
        key_text(object)
    }

    /// The update form of `object`, filled: its fields' values.
    fn form_of(object: &Self::Model) -> FormState {
        let _ = object;
        FormState::new()
    }

    /// Its own pages (`#[own_pages] impl`), added to the site.
    fn own(pages: super::Pages<Self::Lang>) -> super::Pages<Self::Lang> {
        pages
    }

    /// The rows its pages may show: `Query::new()` written by the
    /// derive, or its `query = f` (a member's own loans).
    fn query(ctx: &Ctx) -> Query<Self::Model>;

    /// Its list's searchable columns (`#[search(..)]`).
    fn search() -> Vec<SearchField> {
        Vec::new()
    }

    /// Its list's ordering names and default (`#[ordering(..)]`).
    fn ordering() -> Ordering {
        Ordering::none()
    }

    /// Who may read its page `page` (`list`, `detail`): its rules'
    /// (`#[rule(..)]`). Empty: no one may.
    fn allowed(page: &str) -> Vec<Who>;
}

/// What `like = R` asks of `R`'s model: the set's own, `M`.
#[diagnostic::on_unimplemented(
    message = "`like = R` names a resource of `{Self}`, not of the page set's model `{M}`",
    note = "a page set takes the filters, search and ordering of a resource of its model"
)]
pub trait SameModel<M> {}

impl<M> SameModel<M> for M {}

/// Which of a page set's paths ([`PageSet::path`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetPath {
    /// Its own: its list's, and its objects' below it.
    Own,
    /// Its create form's, below its own (`new` by default).
    Create,
    /// Its update form's, below an object's (`edit`).
    Update,
    /// Its delete page's, below an object's (`delete`).
    Delete,
}

/// The condition on the object of key `value`: its model's key, with its
/// prefix when it has one (`/livres/book_12`).
pub fn by_key<M: Keyed>(value: &str) -> Result<Cond, PageError> {
    let key = zeste::api::resource::key_in_url::<M>(value).ok_or(PageError::NotFound)?;
    let pk = zeste::query::Prefix::root::<M>().col::<zeste::query::KeyOf<M>>(M::PK);
    Ok(pk.eq(key))
}

/// The condition on the object whose `column` is `value`, read as the
/// column's type (`lookup = slug`).
pub fn by_column<T, N>(column: zeste::query::Path<T, N>, value: &str) -> Result<Cond, PageError>
where
    T: std::str::FromStr + zeste::query::Compared<T>,
{
    let value: T = zeste::api::dates::parse(value).map_err(|_| PageError::NotFound)?;
    Ok(column.eq(value))
}

/// An object's key as its URL writes it: with its model's prefix when it
/// has one (`book_12`).
pub fn key_text<M: Keyed>(object: &M) -> String {
    use zeste::query::Key as _;
    let json = object.key().to_json();
    let json = match M::PREFIX {
        Some(prefix) => zeste::api::keys::prefixed(prefix, json),
        None => json,
    };
    match json {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    }
}
