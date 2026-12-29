//! [`Logo`]: the actions of a [`LogoField`], one image an object points to
//! by a foreign key (`set_logo`, `update_logo`, `unset_logo`, `get_logo`).
//!
//! The object's key is written as a model's write (its behaviours and
//! hooks run), and an image let go of is deleted when nothing else uses it.

use std::marker::PhantomData;

use serde_json::Value;

use super::actions::KeyIn;
use super::actions::{
    action, forget, image_body, image_out, image_row, image_schema, new_image_schema, not_found,
    object_schema, owner, quoted,
};
use zeste::api::resource::{insert_from, update_as, whole_row, write_error};
use zeste::api::{
    Action, ActionInput, ApiError, Behaviour, BoxFuture, Ctx, Method, Resource, Writes,
};
use zeste::db::FromColumn;
use zeste::query::{Key, Keyed, Model, Prefix, Update};

/// One image of an object, by a foreign key of its model to the resource
/// `Images` (a logo).
pub trait LogoField: 'static {
    /// The images' resource: what creates, changes and deletes one.
    type Images: Writes<Model: Keyed<Key: FromColumn>>;
    /// What `update_logo` reads, as [`Gallery::Changes`](super::Gallery::Changes).
    type Changes: zeste::api::input::Input<Model = <Self::Images as Resource>::Model>;
    /// The column of the foreign key (`logo_id`).
    const COLUMN: &'static str;
}

/// The actions of a [`LogoField`], answered with the object: `set_logo`
/// (POST, the images' input: an image created, the object pointing to it),
/// `update_logo` (PATCH, what changes of it), `unset_logo` (POST: the
/// object points to none; the image is deleted when nothing else uses
/// it, a gallery's link or another logo's key), `get_logo` (GET: the
/// image).
/// As a real Django application's `ManageLogoAPIViewMixin`.
pub struct Logo<L>(PhantomData<L>);

impl<L: LogoField> Logo<L> {
    /// The image the object points to.
    async fn current<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        id: KeyIn<R>,
    ) -> Result<Option<KeyIn<L::Images>>, ApiError> {
        let sql = format!(
            "SELECT {column} FROM {table} WHERE {pk} = $1",
            column = quoted(L::COLUMN),
            table = quoted(<R::Model as Model>::TABLE),
            pk = quoted(<R::Model as Model>::PK),
        );
        let found: Vec<(Option<KeyIn<L::Images>>,)> = ctx.db.query_sql(&sql, &[id.value()]).await?;
        Ok(found.into_iter().next().and_then(|row| row.0))
    }

    /// The object points to `image`: a write of the model, as Django's
    /// `item.save()`, so its behaviours run (`Tracking`'s `updated`) and
    /// its hooks are told. The resource's own hooks are not: no input.
    async fn point<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        id: KeyIn<R>,
        image: Option<KeyIn<L::Images>>,
    ) -> Result<(), ApiError> {
        use zeste::db::hooks::ModelHooks;
        let root = Prefix::root::<R::Model>();
        let pk = root.col::<KeyIn<R>>(<R::Model as Model>::PK);
        let update = Update::<R::Model>::new().set(root.col::<KeyIn<L::Images>>(L::COLUMN), image);
        let update = <R::Model as zeste::query::ModelWrites>::updating(update);
        let before = match <R::Model as ModelHooks>::ANY {
            true => Some(whole_row::<R::Model>(ctx, id.clone()).await?),
            false => None,
        };
        ctx.db
            .execute(&update.filter(pk.eq(id.clone())))
            .await
            .map_err(write_error)?;
        if let Some(before) = before {
            let after = whole_row::<R::Model>(ctx, id.clone()).await?;
            <R::Model as ModelHooks>::updated(&ctx.db, Some(&before), &after)
                .await
                .map_err(write_error)?;
        }
        Ok(())
    }

    /// `set_logo`: an image created and pointed to; the previous one let go of.
    async fn set<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let id = input.id.ok_or(ApiError::NotFound)?;
        let tx = ctx.db.begin().await?;
        let inner = ctx.with_db(tx.db().clone());
        let image = insert_from::<L::Images>(&inner, &image_body(&input.body)).await?;
        let previous = Self::current::<R>(&inner, id.clone()).await?;
        Self::point::<R>(&inner, id.clone(), Some(image)).await?;
        if let Some(previous) = previous {
            forget::<L::Images>(&inner, previous).await?;
        }
        tx.commit().await.map_err(write_error)?;
        owner::<R>(ctx, input.mode, id, &input.params).await
    }

    /// `update_logo`: the logo changed, as `Changes` reads it.
    async fn change<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let id = input.id.ok_or(ApiError::NotFound)?;
        let tx = ctx.db.begin().await?;
        let inner = ctx.with_db(tx.db().clone());
        let image = Self::current::<R>(&inner, id.clone())
            .await?
            .ok_or_else(not_found)?;
        let current = image_row::<L::Images>(&inner, image.clone()).await?;
        update_as::<L::Images, L::Changes>(&inner, &current, image, &image_body(&input.body))
            .await?;
        tx.commit().await.map_err(write_error)?;
        owner::<R>(ctx, input.mode, id, &input.params).await
    }

    /// `unset_logo`: the object points to none; the image let go of.
    async fn unset<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let id = input.id.ok_or(ApiError::NotFound)?;
        if let Some(previous) = Self::current::<R>(ctx, id.clone()).await? {
            let tx = ctx.db.begin().await?;
            let inner = ctx.with_db(tx.db().clone());
            Self::point::<R>(&inner, id.clone(), None).await?;
            forget::<L::Images>(&inner, previous).await?;
            tx.commit().await.map_err(write_error)?;
        }
        owner::<R>(ctx, input.mode, id, &input.params).await
    }

    /// `get_logo`: the logo, as its resource writes it.
    async fn get<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let id = input.id.ok_or(ApiError::NotFound)?;
        let image = Self::current::<R>(ctx, id).await?.ok_or_else(not_found)?;
        image_out::<L::Images>(ctx, image).await
    }
}

fn set_logo<R: Resource<Model: Keyed<Key: FromColumn>>, L: LogoField>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(Logo::<L>::set::<R>(ctx, input))
}

fn update_logo<R: Resource<Model: Keyed<Key: FromColumn>>, L: LogoField>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(Logo::<L>::change::<R>(ctx, input))
}

fn unset_logo<R: Resource<Model: Keyed<Key: FromColumn>>, L: LogoField>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(Logo::<L>::unset::<R>(ctx, input))
}

fn get_logo<R: Resource<Model: Keyed<Key: FromColumn>>, L: LogoField>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(Logo::<L>::get::<R>(ctx, input))
}

impl<R: Resource<Model: Keyed<Key: FromColumn>>, L: LogoField> Behaviour<R> for Logo<L> {
    type Parameters = ();
    /// The logo's key, which the client writes too (no `WRITES`): a
    /// generated input offers it.
    const COLUMNS: &'static [&'static str] = &[L::COLUMN];
    const ACTIONS: &'static [&'static str] = &["set_logo", "update_logo", "unset_logo", "get_logo"];

    fn actions() -> Vec<Action<R>> {
        vec![
            // An image created: 201, as in a real Django application.
            Action {
                status: 201,
                throttle: None,
                transfer: Default::default(),
                answers: &[],
                ..action(
                    "set_logo",
                    Method::Post,
                    set_logo::<R, L>,
                    "Gives the object a new logo.\n\nThe body is the images' input: a form with the file, or JSON. The answer is the object.",
                    Some(new_image_schema::<L::Images>),
                    object_schema::<R>,
                )
            },
            action(
                "update_logo",
                Method::Patch,
                update_logo::<R, L>,
                "Changes the object's logo: what the body sends. The answer is the object.",
                Some(new_image_schema::<L::Images>),
                object_schema::<R>,
            ),
            action(
                "unset_logo",
                Method::Post,
                unset_logo::<R, L>,
                "The object has no logo any more; the image is kept. The answer is the object.",
                None,
                object_schema::<R>,
            ),
            action(
                "get_logo",
                Method::Get,
                get_logo::<R, L>,
                "The object's logo.",
                None,
                image_schema::<L::Images>,
            ),
        ]
    }
}
