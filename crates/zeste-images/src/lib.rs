//! Images (feature `images`): their width and height read on upload,
//! galleries and logos, resized copies.
//!
//! - **An image column** is a [`File`](zeste::db::types::File) column with
//!   its width and height beside it, set on every write that sends a file
//!   by [`Dimensions`] (Django's `ImageField` with `width_field` and
//!   `height_field`). A file that is not an image is refused. The field
//!   group [`image`] and the behaviour [`Image`] are the usual case
//!   (`image`, `image_width`, `image_height`); [`Picture`] names other
//!   columns.
//! - **Images of their own**: when the images are rows of a table of their
//!   own (a title, credits, an order beside the file), linked to objects,
//!   [`Images`] gives a resource the actions of a gallery
//!   (`add_image`, `update_image`, `remove_image`, `get_image`, through a
//!   link table), and [`Logo`] those of one image (`set_logo`,
//!   `update_logo`, `unset_logo`, `get_logo`, through a foreign key). An
//!   image is created and changed by the images' own resource: its input,
//!   its behaviours (its `Dimensions`), its hooks.
//! - **Resized copies**: [`Sizes`], on the storage, answers
//!   `<name>--cover_256.webp` from `<name>.jpg`.
//!
//! This file holds what reads an image ([`probe`]) and the field group
//! [`image`]; the rest:
//!
//! - `dimensions.rs`: [`Dimensions`] and [`Picture`], an image column's size;
//! - `gallery.rs`: [`Images`], the actions of a [`Gallery`];
//! - `logo.rs`: [`Logo`], the actions of a [`LogoField`];
//! - `actions.rs`: what the two share (the object answered, an image read,
//!   deleted, the schemas);
//! - `sizes.rs`: [`Sizes`], the resized copies.
//!
//! ```ignore
//! # // from: examples/services/src/photos/mod.rs#image
//! /// A photo: its `image`, `image_width` and `image_height`.
//! #[zeste::with_fields(zeste::images::image)]
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "lab_photo")]
//! pub struct Photo {
//!     pub id: PhotoId,
//!     #[column(max_length = 200)]
//!     pub title: String,
//! }
//!
//! /// A photo as it goes out.
//! #[zeste::serializer(model = Photo, fields = all, mandatory(id))]
//! pub struct PhotoOut;
//!
//! /// What is sent: a title, a file.
//! #[zeste::input(model = Photo, fields(title, image))]
//! pub struct PhotoIn;
//!
//! /// Everyone sees the photos; the staff sends them.
//! #[derive(Resource)]
//! #[resource(model = Photo, path = "photos", out = PhotoOut, input = PhotoIn,
//!            behaviours(Image))]
//! #[rule(staff)]
//! #[rule(anyone, actions(list, retrieve))]
//! #[ordering(by(id), default("-id"))]
//! pub struct PhotoResource;
//! ```

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

use std::io::Cursor;

mod actions;
mod dimensions;
mod gallery;
mod logo;
mod sizes;

pub use dimensions::{Dimensions, Image, ImageColumns, Picture};
pub use gallery::{Gallery, ImageChoice, Images};
pub use logo::{Logo, LogoField};
pub use sizes::{COPIES, Sizes};

/// What an image's first bytes tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    /// Its width, in pixels.
    pub width: u32,
    /// Its height, in pixels.
    pub height: u32,
    /// Its type: `image/jpeg`, `image/png`, `image/gif`, `image/webp`.
    pub mime: &'static str,
}

/// The size and type of an image, read from its header: `None` for what
/// is not an image of a type zeste reads (JPEG, PNG, GIF, WebP).
///
/// The size is the one stored, before an EXIF orientation is applied: what
/// PIL, and so Django, read.
pub fn probe(bytes: &[u8]) -> Option<Info> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    if !sizes::READ.contains(&format) {
        return None;
    }
    let (width, height) = reader.into_dimensions().ok()?;
    Some(Info {
        width,
        height,
        mime: format.to_mime_type(),
    })
}

/// Django's message, for a file that is not an image.
pub const NOT_AN_IMAGE: &str =
    "Upload a valid image. The file you uploaded was either not an image or a corrupted image.";

// `image`, `image_width` and `image_height`, for [`Image`]. (`#[with_fields(zeste::images::image)]`)
zeste::field_group!(
    pub image {
        #[column(max_length = 500)]
        pub image: ::core::option::Option<::zeste::db::types::File>,
        pub image_width: ::core::option::Option<i32>,
        pub image_height: ::core::option::Option<i32>,
    }
);
