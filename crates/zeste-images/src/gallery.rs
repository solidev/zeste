//! [`Images`]: the actions of a [`Gallery`], images that are rows of their
//! own resource linked to an object by a table of two columns
//! (`add_image`, `update_image`, `remove_image`, `get_image`).
//!
//! Each action is a function of the resource (`add_image::<R, G>`) that
//! runs a method of `Images<G>` in a transaction, then answers the object.

use std::marker::PhantomData;

use serde_json::Value;

use super::actions::KeyIn;
use super::actions::{
    action, changed_image_schema, forget, image_body, image_key_schema, image_out, image_row,
    image_schema, new_image_schema, not_found, object_schema, owner, quoted, sent_id,
};
use zeste::api::resource::{insert_from, update_as, write_error};
use zeste::api::{
    Action, ActionInput, ApiError, Behaviour, BoxFuture, Ctx, Method, Resource, Writes,
};
use zeste::db::FromColumn;
use zeste::query::{Key, Keyed};

/// A gallery: the images of an object, rows of the resource `Images`,
/// linked to it by a table of two columns (Django's many-to-many).
pub trait Gallery: 'static {
    /// The images' resource: what creates, changes and deletes one.
    type Images: Writes<Model: Keyed<Key: FromColumn>>;
    /// What `update_image` reads: the fields of an image that may change
    /// (an `ImageUpdateSerializer`, in Django), or the images' input itself.
    type Changes: zeste::api::input::Input<Model = <Self::Images as Resource>::Model>;
    /// The link table (`catalog_family_images`).
    const LINK: &'static str;
    /// Its column of the object (`family_id`).
    const FROM: &'static str;
    /// Its column of the image (`image_id`).
    const TO: &'static str;
}

/// The actions of a [`Gallery`], answered with the object:
///
/// | Action | | Body |
/// | --- | --- | --- |
/// | `add_image` | POST | the images' input (a form with the file): an image created, linked; 201 |
/// | `update_image` | PATCH | `id`, and what changes of the image ([`Gallery::Changes`]) |
/// | `remove_image` | POST | `pk`: the image unlinked and deleted |
/// | `get_image` | GET | `?image=<id>`: answered with the image |
///
/// As a real Django application's `ManageImagesAPIViewMixin`. The resource's rules name the
/// actions; the images' resource's own rules are not asked: who may change
/// the object may change its images.
pub struct Images<G>(PhantomData<G>);

impl<G: Gallery> Images<G> {
    /// Is the image `image` one of the object `id`'s?
    async fn linked<R: Resource>(
        ctx: &Ctx,
        id: &KeyIn<R>,
        image: &KeyIn<G::Images>,
    ) -> Result<bool, ApiError> {
        let sql = format!(
            "SELECT 1 FROM {link} WHERE {from} = $1 AND {to} = $2",
            link = quoted(G::LINK),
            from = quoted(G::FROM),
            to = quoted(G::TO),
        );
        let found: Vec<(i32,)> = ctx.db.query_sql(&sql, &[id.value(), image.value()]).await?;
        Ok(!found.is_empty())
    }

    /// The image the request names, one of the object's.
    async fn named<R: Resource>(
        ctx: &Ctx,
        id: &KeyIn<R>,
        image: Option<KeyIn<G::Images>>,
    ) -> Result<KeyIn<G::Images>, ApiError> {
        let image = image.ok_or_else(not_found)?;
        match Self::linked::<R>(ctx, id, &image).await? {
            true => Ok(image),
            false => Err(not_found()),
        }
    }

    /// `add_image`: an image created by the images' resource and linked to
    /// the object.
    async fn add<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let id = input.id.ok_or(ApiError::NotFound)?;
        let tx = ctx.db.begin().await?;
        let inner = ctx.with_db(tx.db().clone());
        let image = insert_from::<G::Images>(&inner, &image_body(&input.body)).await?;
        let sql = format!(
            "INSERT INTO {link} ({from}, {to}) VALUES ($1, $2)",
            link = quoted(G::LINK),
            from = quoted(G::FROM),
            to = quoted(G::TO),
        );
        inner
            .db
            .execute_sql(&sql, &[id.value(), image.value()])
            .await
            .map_err(write_error)?;
        inner.db.wrote(G::LINK);
        tx.commit().await.map_err(write_error)?;
        owner::<R>(ctx, input.mode, id, &input.params).await
    }

    /// `update_image`: an image of the object changed, as `Changes` reads it.
    async fn change<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let id = input.id.ok_or(ApiError::NotFound)?;
        let body = &input.body;
        let image = sent_id(body.get("id").or_else(|| body.get("pk")));
        let tx = ctx.db.begin().await?;
        let inner = ctx.with_db(tx.db().clone());
        let image = Self::named::<R>(&inner, &id, image).await?;
        let current = image_row::<G::Images>(&inner, image.clone()).await?;
        update_as::<G::Images, G::Changes>(&inner, &current, image, &image_body(body)).await?;
        tx.commit().await.map_err(write_error)?;
        owner::<R>(ctx, input.mode, id, &input.params).await
    }

    /// `remove_image`: an image unlinked, and deleted when nothing else
    /// uses it.
    async fn remove<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let id = input.id.ok_or(ApiError::NotFound)?;
        let body = &input.body;
        let image = sent_id(body.get("pk").or_else(|| body.get("id")));
        let tx = ctx.db.begin().await?;
        let inner = ctx.with_db(tx.db().clone());
        let image = Self::named::<R>(&inner, &id, image).await?;
        // This object's link only: another gallery keeps the image.
        let sql = format!(
            "DELETE FROM {link} WHERE {from} = $1 AND {to} = $2",
            link = quoted(G::LINK),
            from = quoted(G::FROM),
            to = quoted(G::TO),
        );
        inner
            .db
            .execute_sql(&sql, &[id.value(), image.value()])
            .await
            .map_err(write_error)?;
        inner.db.wrote(G::LINK);
        forget::<G::Images>(&inner, image).await?;
        tx.commit().await.map_err(write_error)?;
        owner::<R>(ctx, input.mode, id, &input.params).await
    }

    /// `get_image`: an image of the object, as its resource writes it.
    async fn get<R: Resource<Model: Keyed<Key: FromColumn>>>(
        ctx: &Ctx,
        input: ActionInput<R>,
    ) -> Result<Value, ApiError> {
        let id = input.id.ok_or(ApiError::NotFound)?;
        let image = ctx
            .parameters::<ImageChoice>()
            .image
            .as_deref()
            .and_then(|text| <KeyIn<G::Images> as Key>::parse(text.trim()));
        let image = Self::named::<R>(ctx, &id, image).await?;
        image_out::<G::Images>(ctx, image).await
    }
}

fn add_image<R: Resource<Model: Keyed<Key: FromColumn>>, G: Gallery>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(Images::<G>::add::<R>(ctx, input))
}

fn update_image<R: Resource<Model: Keyed<Key: FromColumn>>, G: Gallery>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(Images::<G>::change::<R>(ctx, input))
}

fn remove_image<R: Resource<Model: Keyed<Key: FromColumn>>, G: Gallery>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(Images::<G>::remove::<R>(ctx, input))
}

fn get_image<R: Resource<Model: Keyed<Key: FromColumn>>, G: Gallery>(
    ctx: &Ctx,
    input: ActionInput<R>,
) -> BoxFuture<'_, Result<Value, ApiError>> {
    Box::pin(Images::<G>::get::<R>(ctx, input))
}

/// What [`Images`]' `get_image` reads.
#[derive(Debug, Default, zeste::Parameters)]
#[parameters(on(get_image))]
pub struct ImageChoice {
    /// The key of the image of the gallery to send (a number, a UUID);
    /// without it, or not one of the gallery's, a 404.
    pub image: Option<String>,
}

impl<R: Resource<Model: Keyed<Key: FromColumn>>, G: Gallery> Behaviour<R> for Images<G> {
    type Parameters = ImageChoice;
    const ACTIONS: &'static [&'static str] =
        &["add_image", "update_image", "remove_image", "get_image"];

    fn actions() -> Vec<Action<R>> {
        vec![
            // An image created: 201, as in a real Django application.
            Action {
                status: 201,
                throttle: None,
                transfer: Default::default(),
                answers: &[],
                ..action(
                    "add_image",
                    Method::Post,
                    add_image::<R, G>,
                    "Adds an image to the object's gallery.\n\nThe body is the images' input: a form with the file, or JSON. The answer is the object.",
                    Some(new_image_schema::<G::Images>),
                    object_schema::<R>,
                )
            },
            action(
                "update_image",
                Method::Patch,
                update_image::<R, G>,
                "Changes an image of the object's gallery.\n\nThe body has the image's `id` and what changes. The answer is the object.",
                Some(changed_image_schema::<G::Images>),
                object_schema::<R>,
            ),
            action(
                "remove_image",
                Method::Post,
                remove_image::<R, G>,
                "Takes an image out of the object's gallery and deletes it.\n\nThe body is `{\"pk\": id}`. The answer is the object.",
                Some(image_key_schema::<G::Images>),
                object_schema::<R>,
            ),
            action(
                "get_image",
                Method::Get,
                get_image::<R, G>,
                "An image of the object's gallery: `?image=<id>`.",
                None,
                image_schema::<G::Images>,
            ),
        ]
    }
}
