//! Resized copies of images, made when first asked for, then kept.
//!
//! This file holds [`Sizes`] and the types of a copy asked for (`Asked`,
//! `Operation`, `Kind`), read by the children: `name.rs` reads a copy's
//! name, `make.rs` makes the copy, `offered.rs` names those of a page's
//! `srcset`.

mod make;
mod name;
mod offered;
#[cfg(test)]
mod tests;

use image::ImageFormat;

use make::make;
use name::parse;
use zeste::api::ApiError;
use zeste_storage::Storage;

/// The types an image is read in.
pub(super) const READ: &[ImageFormat] = &[
    ImageFormat::Jpeg,
    ImageFormat::Png,
    ImageFormat::Gif,
    ImageFormat::WebP,
];

/// Resized copies of the stored images, asked for by their name, as
/// a real Django application's image server names them:
///
/// ```text
/// <folder>/<name>--<operation>[--<operation>…].<type>
/// ```
///
/// `stations/2c/03a1…/gare--cover_256.webp` is `stations/2c/03a1…/gare.jpg`
/// (or `.png`, whatever its type), cut to fill 256 × 256, in WebP.
///
/// | Operation | |
/// | --- | --- |
/// | `resize_<w>[_<h>]` | scaled to fit in `w` × `h`; with one side (the other missing or `0`), that side exactly, the other following |
/// | `contain_<w>[_<h>[_<color>]]` | scaled to fit, centred on a `w` × `h` background (`transparent`, `white`, `black`, `ff8800`, …); `h` is `w` by default |
/// | `cover_<w>[_<h>]` | scaled to fill `w` × `h`, the overflow cut, centred |
///
/// Types: `webp`, `png`, `jpg` (`jpeg`). The orientation a camera wrote
/// (EXIF) is applied first.
///
/// A copy is made the first time it is asked for, then stored: in the
/// storage below `_sizes/`, or in another one ([`Sizes::copies`]). An
/// image's key never changes content, so neither does a copy's. Sides are
/// at most [`Sizes::max`] (2,048 pixels); [`Sizes::only`] restricts them to
/// a list, so that a client cannot fill the storage with every size.
#[derive(Clone)]
pub struct Sizes {
    max: u32,
    only: Option<Vec<u32>>,
    quality: f32,
    copies: Option<Storage>,
}

/// Where the copies are kept in the storage of the images, when they are.
pub const COPIES: &str = "_sizes";

impl Default for Sizes {
    fn default() -> Self {
        Sizes::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Operation {
    Resize(u32, u32),
    Contain(u32, u32, [u8; 4]),
    Cover(u32, u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Webp,
    Png,
    Jpeg,
}

impl Kind {
    /// The type an answer of this kind is sent with.
    fn mime(self) -> &'static str {
        match self {
            Kind::Webp => "image/webp",
            Kind::Png => "image/png",
            Kind::Jpeg => "image/jpeg",
        }
    }
}

/// A copy asked for: its image, and what is done to it.
#[derive(Debug, PartialEq)]
struct Asked {
    /// The image's folder (`""` at the top).
    folder: String,
    /// Its name without its type.
    stem: String,
    operations: Vec<Operation>,
    kind: Kind,
}

impl Sizes {
    /// Copies of any size up to 2,048 pixels, at quality 70, stored beside
    /// the images.
    pub fn new() -> Sizes {
        Sizes {
            max: 2048,
            only: None,
            quality: 70.0,
            copies: None,
        }
    }

    /// The largest side a copy may have.
    pub fn max(mut self, pixels: u32) -> Sizes {
        self.max = pixels;
        self
    }

    /// Only these sides (`[48, 256, 512]`): another is not found.
    pub fn only(mut self, sides: &[u32]) -> Sizes {
        self.only = Some(sides.to_vec());
        self
    }

    /// The quality of a WebP or a JPEG copy, 0 to 100 (70 by default).
    pub fn quality(mut self, quality: f32) -> Sizes {
        self.quality = quality.clamp(0.0, 100.0);
        self
    }

    /// Keeps the copies in another storage, at the key they are asked by:
    /// when the images' own is read-only, or should hold only them.
    pub fn copies(mut self, storage: Storage) -> Sizes {
        self.copies = Some(storage);
        self
    }

    /// Do the copies go into the images' storage?
    pub(crate) fn copies_alongside(&self) -> bool {
        self.copies.is_none()
    }

    /// Are the sides `asked` within the maximum, and in the list when there
    /// is one?
    fn allowed(&self, asked: &Asked) -> bool {
        let side =
            |s: u32| s == 0 || (s <= self.max && self.only.as_ref().is_none_or(|o| o.contains(&s)));
        asked.operations.iter().all(|op| match *op {
            Operation::Resize(w, h) => side(w) && side(h),
            Operation::Contain(w, h, _) | Operation::Cover(w, h) => side(w) && side(h),
        })
    }

    /// The copy `key` of an image of `storage`, and its type: the stored
    /// one, or made now and stored. `None` when `key` names no copy, or
    /// a copy of no image, or a size that is not allowed.
    pub async fn get(
        &self,
        storage: &Storage,
        key: &str,
    ) -> Result<Option<(Vec<u8>, &'static str)>, ApiError> {
        let Some(asked) = parse(key) else {
            return Ok(None);
        };
        if !self.allowed(&asked) {
            return Ok(None);
        }
        let (copies, kept) = match &self.copies {
            Some(copies) => (copies, key.to_owned()),
            None => (storage, format!("{COPIES}/{key}")),
        };
        let mime = asked.kind.mime();
        if let Some(bytes) = copies.get(&kept).await? {
            return Ok(Some((bytes, mime)));
        }
        let Some(original) = storage.named(&asked.folder, &asked.stem).await? else {
            return Ok(None);
        };
        let Some(bytes) = storage.get(&original).await? else {
            return Ok(None);
        };
        let (operations, kind, quality) = (asked.operations, asked.kind, self.quality);
        let made = tokio::task::spawn_blocking(move || make(&bytes, &operations, kind, quality))
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
        let made = match made {
            Ok(made) => made,
            Err(error) => {
                tracing::warn!(target: "zeste::images", key = original, %error, "not an image zeste reads");
                return Ok(None);
            }
        };
        copies.put(&kept, &made).await?;
        Ok(Some((made, mime)))
    }
}

impl zeste_storage::Copies for Sizes {
    fn alongside(&self) -> Option<&'static str> {
        self.copies_alongside().then_some(COPIES)
    }

    fn offered(&self, key: &str, width: u32) -> Vec<(u32, String)> {
        self.offered_of(key, width)
    }

    fn copy<'a>(
        &'a self,
        storage: &'a Storage,
        key: &'a str,
    ) -> zeste::api::BoxFuture<'a, Result<Option<zeste_storage::Copied>, ApiError>> {
        Box::pin(self.get(storage, key))
    }
}
