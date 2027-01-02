//! Where the files are: the bucket made before the first file
//! ([`Storage::init`], the command `storage-init`), and the warning of a
//! storage nobody chose, at its first write.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use super::Storage;

/// What [`Storage::init`] found, or made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The bucket was not there: it is made.
    BucketMade(String),
    /// The bucket is there.
    Bucket(String),
    /// The folder, there from the application's start
    /// ([`Storage::local`]).
    Folder(PathBuf),
}

/// The default folder, when no variable chose one, and whether a write
/// said so already.
pub(super) struct Unchosen {
    said: AtomicBool,
}

impl Storage {
    /// Makes the S3 bucket when it is not there, with the storage's own
    /// credentials: what a new S3 server (MinIO, RustFS…) needs before its
    /// first file. A folder is there already. Also the command
    /// `storage-init`; run again, it changes nothing.
    pub async fn init(&self) -> Result<Place, String> {
        #[cfg(feature = "s3")]
        if let Some(bucket) = &self.inner.bucket {
            return bucket.init().await;
        }
        let folder = self.inner.folder.clone();
        folder
            .map(Place::Folder)
            .ok_or_else(|| "this storage is neither a folder nor a bucket".to_owned())
    }

    /// A storage of the default folder, which no variable chose.
    pub(super) fn unchosen(self) -> Storage {
        let said = AtomicBool::new(false);
        self.change(|inner| inner.unchosen = Some(Unchosen { said }))
    }

    /// Before a write: the first in the default folder says where that is.
    pub(super) fn say_where(&self) {
        let Some(unchosen) = &self.inner.unchosen else {
            return;
        };
        if !unchosen.said.swap(true, Ordering::Relaxed) {
            let folder = self.inner.folder.clone().unwrap_or_default();
            tracing::warn!(
                target: "zeste::storage",
                "ZESTE_STORAGE is not set: files are written in {}",
                folder.display()
            );
        }
    }
}
