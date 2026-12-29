//! A front end's files built into the binary: `#[zeste::pages::embed("…")]`
//! on a struct (rust-embed's derive, which reads the folder when the code
//! compiles; a debug build reads it from the disk instead, so a CSS
//! changed shows without a build), served by [`Assets::embedded`].

use std::sync::Arc;

use super::{Assets, Source};

/// A file of the binary by its path: its bytes, its `ETag` (of its
/// SHA-256, computed when the code compiled).
pub(super) type Get = Arc<dyn Fn(&str) -> Option<(Vec<u8>, String)> + Send + Sync>;

impl Assets {
    /// The files of `E` (`#[zeste::pages::embed("front/dist/assets")] struct
    /// Front;`) at `path/…`, kept a year (`immutable`) as a folder's;
    /// `.cache(..)` and `.spa(..)` as for [`Assets::folder`].
    pub fn embedded<E: rust_embed::RustEmbed>(path: &str) -> Assets {
        let mut assets = Assets::folder(path, "");
        assets.source = Source::Embedded(Arc::new(|file: &str| {
            let file = E::get(file)?;
            let hash = file.metadata.sha256_hash();
            let tag: String = hash[..12].iter().map(|b| format!("{b:02x}")).collect();
            Some((file.data.into_owned(), format!("\"{tag}\"")))
        }));
        assets
    }
}
