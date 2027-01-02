//! A form read and written as the API writes: [`PageCall::input`] reads
//! it with an input (`#[derive(Input)]`, `#[zeste::input]`), its types,
//! the keys it points to and what must be unique checked;
//! [`PageCall::create`], [`PageCall::update`] and [`PageCall::delete`]
//! write the model, its behaviours and hooks run, in a transaction. A
//! refused form is a [`FormState`], for the template to show it again.

use zeste::query::{Delete, KeyOf, Keyed, Prefix};

use super::call::PageCall;
use super::form_state::FormState;
use super::html::PageError;
use super::lang::SiteLanguage;
use zeste::api::form_body::form_body;
use zeste::api::input::{self, Input};
use zeste::api::{ApiError, Ctx};
use zeste::db::FromRow;

/// What a form's write gives: `Ok(value)` written, `Err(form)` refused
/// (shown again with its errors); a failure (the database) is the outer
/// `Err`, the 500 page.
pub type Written<T> = Result<Result<T, FormState>, PageError>;

/// What a model needs to be written from a page.
pub trait PageModel:
    Keyed + FromRow + zeste::query::ModelWrites + zeste::db::hooks::ModelHooks + Send + Sync
{
}
impl<M> PageModel for M where
    M: Keyed + FromRow + zeste::query::ModelWrites + zeste::db::hooks::ModelHooks + Send + Sync
{
}

impl<L: SiteLanguage> PageCall<L> {
    /// The form posted, read by `I`: `Ok(Ok(input))`, or `Ok(Err(form))`
    /// with each field's errors. Nothing written.
    pub async fn input<I: Input>(&self) -> Written<I> {
        let ctx = self.ctx.reading_a_form();
        let read = input::read::<I>(&ctx, &self.body(), false, None).await;
        self.written(read)
    }

    /// The form posted, read by `I` and written as a new object: its key,
    /// or the form refused.
    pub async fn create<I>(&self) -> Written<KeyOf<I::Model>>
    where
        I: Input,
        I::Model: PageModel,
    {
        self.create_with::<I>(|insert| insert).await
    }

    /// The same, `complete` setting the columns the page sets itself (the
    /// signed-in user as the author).
    pub async fn create_with<I>(
        &self,
        complete: impl FnOnce(zeste::query::Insert<I::Model>) -> zeste::query::Insert<I::Model>,
    ) -> Written<KeyOf<I::Model>>
    where
        I: Input,
        I::Model: PageModel,
    {
        let body = self.body();
        self.in_transaction(async |ctx| {
            zeste::api::resource::insert_input::<I>(ctx, &body, complete).await
        })
        .await
    }

    /// The form posted, read by `I` and written over `current`: every
    /// field the form has (a checkbox left unticked listed as
    /// `unchecked`).
    pub async fn update<I>(&self, current: &I::Model) -> Written<()>
    where
        I: Input,
        I::Model: PageModel,
    {
        let (body, id) = (self.body(), current.key());
        self.in_transaction(async |ctx| {
            zeste::api::resource::update_input::<I>(ctx, current, id, &body, true).await
        })
        .await
    }

    /// Deletes `row`: its model's hooks first (`deleting`), in a
    /// transaction. A row others point to is refused by the database: the
    /// 500 page, unless the page checks it before.
    pub async fn delete<M: PageModel + zeste::query::Model>(
        &self,
        row: &M,
    ) -> Result<(), PageError> {
        let tx = self.ctx.db.begin().await?;
        let db = tx.db().clone();
        <M as zeste::db::hooks::ModelHooks>::deleting(&db, row).await?;
        let pk = Prefix::root::<M>().col::<KeyOf<M>>(M::PK);
        db.delete(&Delete::<M>::new().filter(pk.eq(row.key())))
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// The form posted, as a body an input reads.
    fn body(&self) -> serde_json::Value {
        form_body(self.form().fields())
    }

    /// `write` in a transaction committed when it succeeds; a refusal is
    /// the form again.
    async fn in_transaction<T>(
        &self,
        write: impl AsyncFnOnce(&Ctx) -> Result<T, ApiError>,
    ) -> Written<T> {
        let tx = self.ctx.db.begin().await?;
        let ctx = self.ctx.reading_a_form().with_db(tx.db().clone());
        match self.written(write(&ctx).await)? {
            Ok(value) => {
                tx.commit().await?;
                Ok(Ok(value))
            }
            Err(form) => {
                tx.rollback().await?;
                Ok(Err(form))
            }
        }
    }

    /// What an API's function gave for the form posted, as the form's
    /// writes give theirs: a refusal (each field's errors) is the form
    /// again, another error the page's.
    pub fn written<T>(&self, read: Result<T, ApiError>) -> Written<T> {
        match read {
            Ok(value) => Ok(Ok(value)),
            Err(ApiError::Validation(errors)) => {
                let values = self.form().fields().to_vec();
                Ok(Err(FormState::refused(values, errors.flat_in(self))))
            }
            Err(other) => Err(other.into()),
        }
    }
}
