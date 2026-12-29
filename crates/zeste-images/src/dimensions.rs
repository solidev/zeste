//! An image column's width, height and type, set on the writes that send
//! its file: [`Dimensions`], a behaviour, and [`Picture`], the columns it
//! writes ([`ImageColumns`] for the field group [`image`](super::image)).
//!
//! The file is the request's upload, or the storage's for a key sent as it
//! is; [`probe`](super::probe) reads its header.

use std::marker::PhantomData;
use std::sync::Arc;

use super::{Info, NOT_AN_IMAGE, probe};
use zeste::api::files::FilesService;
use zeste::api::{ApiError, Behaviour, Ctx, Resource};
use zeste::query::{Insert, Keyed, Prefix, Update, Value as Sql};

fn invalid(field: &str, message: &str) -> ApiError {
    // The field is the one the caller names.
    ApiError::field_unchecked(field, message)
}

/// The columns of an image: its file, and where [`Dimensions`] writes its
/// size and its type.
pub trait Picture: 'static {
    /// The `File` column; also the input's field, for an error.
    const FILE: &'static str;
    /// The column of its width, in pixels.
    const WIDTH: &'static str;
    /// The column of its height, in pixels.
    const HEIGHT: &'static str;
    /// The column of its type (`image/png`); empty when the model does not
    /// keep it.
    const TYPE: &'static str = "";
}

/// Sets the width and height (and the type) of an image on every write
/// that sends its file, and refuses a file that is not an image. A write
/// that removes the file empties them.
///
/// The content is the request's upload ([`Ctx::upload`]), or, for a key
/// sent as it is, the storage's.
pub struct Dimensions<P>(PhantomData<P>);

/// The columns of the field group [`image`].
pub struct ImageColumns;

impl Picture for ImageColumns {
    const FILE: &'static str = "image";
    const WIDTH: &'static str = "image_width";
    const HEIGHT: &'static str = "image_height";
}

/// [`Dimensions`] of the field group [`image`].
pub type Image = Dimensions<ImageColumns>;

/// What a write does to an image's size: nothing, empties it, sets it.
enum Measured {
    Unchanged,
    Removed,
    Set(Info),
}

impl<P: Picture> Dimensions<P> {
    /// What a write that sends `sent` as the file does to the size: the
    /// file read from the upload or the storage, and probed.
    async fn measure(ctx: &Ctx, sent: Option<&Sql>) -> Result<Measured, ApiError> {
        let key = match sent {
            None => return Ok(Measured::Unchanged),
            Some(Sql::Null) => return Ok(Measured::Removed),
            Some(Sql::Text(key)) if key.is_empty() => return Ok(Measured::Removed),
            Some(Sql::Text(key)) => key,
            Some(_) => return Ok(Measured::Unchanged),
        };
        let bytes = match ctx.upload(key) {
            Some(upload) => Some(upload.bytes),
            None => match ctx.service::<FilesService>() {
                Some(FilesService(files)) => files.get(key).await?.map(Arc::new),
                None => None,
            },
        };
        let Some(bytes) = bytes else {
            return Err(invalid(P::FILE, "This file is not in the storage."));
        };
        match probe(&bytes) {
            Some(info) => Ok(Measured::Set(info)),
            None => Err(invalid(P::FILE, NOT_AN_IMAGE)),
        }
    }

    fn values(measured: &Measured) -> (Option<i32>, Option<i32>, Option<String>) {
        match measured {
            Measured::Set(info) => (
                i32::try_from(info.width).ok(),
                i32::try_from(info.height).ok(),
                Some(info.mime.to_owned()),
            ),
            _ => (None, None, None),
        }
    }
}

impl<R: Resource<Model: Keyed>, P: Picture> Behaviour<R> for Dimensions<P> {
    type Parameters = ();
    const COLUMNS: &'static [&'static str] = &[P::FILE, P::WIDTH, P::HEIGHT];
    /// The size, and the type when the picture has one (an empty name is
    /// no column), measured when a file is sent: a generated input leaves
    /// them out, and offers the file.
    const WRITES: &'static [&'static str] = &[P::WIDTH, P::HEIGHT, P::TYPE];

    async fn creating(ctx: &Ctx, insert: Insert<R::Model>) -> Result<Insert<R::Model>, ApiError> {
        let measured = Self::measure(ctx, insert.literal(P::FILE)).await?;
        if let Measured::Unchanged = measured {
            return Ok(insert);
        }
        let (width, height, mime) = Self::values(&measured);
        let root = Prefix::root::<R::Model>();
        let mut insert = insert
            .value(root.col::<i64>(P::WIDTH), width)
            .value(root.col::<i64>(P::HEIGHT), height);
        if !P::TYPE.is_empty() {
            insert = insert.value(root.col::<String>(P::TYPE), mime);
        }
        Ok(insert)
    }

    async fn updating(
        ctx: &Ctx,
        _current: &R::Model,
        update: Update<R::Model>,
    ) -> Result<Update<R::Model>, ApiError> {
        let measured = Self::measure(ctx, update.literal(P::FILE)).await?;
        if let Measured::Unchanged = measured {
            return Ok(update);
        }
        let (width, height, mime) = Self::values(&measured);
        let root = Prefix::root::<R::Model>();
        let mut update = update
            .set(root.col::<i64>(P::WIDTH), width)
            .set(root.col::<i64>(P::HEIGHT), height);
        if !P::TYPE.is_empty() {
            update = update.set(root.col::<String>(P::TYPE), mime);
        }
        Ok(update)
    }
}
