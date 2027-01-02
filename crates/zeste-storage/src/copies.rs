//! [`Copies`]: files a storage answers on its served path without storing
//! them under that key: the images' resized copies (`zeste::images::Sizes`),
//! made when first asked for. A trait, so that the plugin that makes them
//! (zeste-images) is not the storage's.

use super::Storage;
use zeste::api::{ApiError, BoxFuture};

/// A copy's bytes and its type (`image/webp`).
pub type Copied = (Vec<u8>, &'static str);

/// Copies of a storage's files, answered on its served path
/// ([`Storage::sizes`]).
pub trait Copies: Send + Sync + 'static {
    /// The folder the copies are kept in inside the storage itself, when
    /// they are (`_sizes`): its files are not originals.
    fn alongside(&self) -> Option<&'static str>;

    /// The copies a page offers of the image `key`, `width` wide
    /// ([`Storage::srcset`]): the width and the key of each, the narrowest
    /// first. None by default.
    fn offered(&self, key: &str, width: u32) -> Vec<(u32, String)> {
        let _ = (key, width);
        Vec::new()
    }

    /// The copy `key` of a file of `storage`, and its type; `None` when
    /// `key` names no copy.
    fn copy<'a>(
        &'a self,
        storage: &'a Storage,
        key: &'a str,
    ) -> BoxFuture<'a, Result<Option<Copied>, ApiError>>;
}
