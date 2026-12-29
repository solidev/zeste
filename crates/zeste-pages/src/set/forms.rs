//! A page set's forms: its create page (`new`), each object's update
//! page (`edit`) and delete page (`delete`), each a `GET` that shows the
//! form and a `POST` that writes, as a function page writes
//! (`page.create::<I>()`, `page.update::<I>(&row)`, `page.delete(&row)`).

use super::super::call::PageCall;
use super::super::form_state::FormState;
use super::super::html::{Html, PageError};
use super::serve::object;
use super::{DetailTemplate, FormTemplate, PageSet};

/// The create form, empty.
pub(super) async fn create_form<S: PageSet>(page: PageCall<S::Lang>) -> Result<Html, PageError> {
    Html::of(S::Form::new(FormState::new(), None, &page).await?)
}

/// The create form posted: written, and its object's page (or the
/// list); refused, the form again with a 422.
pub(super) async fn create<S: PageSet>(page: PageCall<S::Lang>) -> Result<Html, PageError> {
    match page.create::<S::Input>().await? {
        Ok(key) => {
            let pk = zeste::query::Prefix::root::<S::Model>()
                .col::<zeste::query::KeyOf<S::Model>>(<S::Model as zeste::query::Model>::PK);
            let query = S::query(&page.ctx).filter(pk.eq(key)).limit(1);
            let created = page.ctx.db.first(&query).await?;
            Ok(Html::redirect(&written::<S>(&page, created.as_ref())))
        }
        Err(form) => Ok(Html::of(S::Form::new(form, None, &page).await?)?.status(422)),
    }
}

/// The update form, filled from the object.
pub(super) async fn update_form<S: PageSet>(page: PageCall<S::Lang>) -> Result<Html, PageError> {
    let current = object::<S>(&page).await?;
    let form = S::form_of(&current);
    Html::of(S::Form::new(form, Some(current), &page).await?)
}

/// The update form posted: written, and the object's page; refused, the
/// form again with a 422.
pub(super) async fn update<S: PageSet>(page: PageCall<S::Lang>) -> Result<Html, PageError> {
    let current = object::<S>(&page).await?;
    match page.update::<S::Input>(&current).await? {
        Ok(()) => {
            let lookup = super::super::set::by_key::<S::Model>(&super::key_text(&current))?;
            let query = S::query(&page.ctx).filter(lookup).limit(1);
            let changed = page.ctx.db.first(&query).await?;
            Ok(Html::redirect(&written::<S>(&page, changed.as_ref())))
        }
        Err(form) => {
            let html = Html::of(S::Form::new(form, Some(current), &page).await?)?;
            Ok(html.status(422))
        }
    }
}

/// The delete page: the object, and a form to confirm.
pub(super) async fn delete_form<S: PageSet>(page: PageCall<S::Lang>) -> Result<Html, PageError> {
    let current = object::<S>(&page).await?;
    Html::of(S::Delete::new(current, &page).await?)
}

/// The deletion confirmed: the list (or the site's root).
pub(super) async fn delete<S: PageSet>(page: PageCall<S::Lang>) -> Result<Html, PageError> {
    let current = object::<S>(&page).await?;
    page.delete(&current).await?;
    Ok(Html::redirect(&written::<S>(&page, None)))
}

/// Where a write sends the reader: the object's page when the set has
/// one, else its list, else the site's root.
fn written<S: PageSet>(page: &PageCall<S::Lang>, object: Option<&S::Model>) -> String {
    match object {
        Some(object) if S::DETAIL => page.url(
            &format!("{}:detail", S::NAME),
            &[(S::LOOKUP, &S::lookup_value(object))],
        ),
        _ if S::LIST => page.url(&format!("{}:list", S::NAME), &[]),
        _ => "/".to_owned(),
    }
}
