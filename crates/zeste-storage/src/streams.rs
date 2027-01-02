//! A file stored as it comes ([`Storage::put_stream`]): an upload read
//! part by part (`zeste::api::Uploads`), written in parts of a few MiB
//! (an S3 multipart upload, a temporary file on a disk), never held
//! whole; there under its key once whole, nothing left of it on an error.

use futures_util::StreamExt as _;
use object_store::{ObjectStoreExt as _, WriteMultipart};
use sha1::{Digest, Sha1};

use super::Storage;
use zeste::api::uploads::{Saved, refused};
use zeste::api::{ApiError, Pieces};

/// Parts sent to the store at once: what is held besides the piece read.
const AT_ONCE: usize = 2;

impl Storage {
    /// Stores `pieces` under `key` as they come: its size and its
    /// content's SHA-1 once stored. The key is the caller's (a hash
    /// cannot name a file not yet read). An error of the pieces (a body
    /// past its limit: its `413`) leaves nothing stored.
    pub async fn put_stream(&self, key: &str, mut pieces: Pieces) -> Result<Saved, ApiError> {
        self.say_where();
        let failed = |e: object_store::Error| ApiError::Internal(format!("storing {key}: {e}"));
        let upload = self
            .inner
            .store
            .put_multipart(&Self::key(key)?)
            .await
            .map_err(failed)?;
        let mut writer = WriteMultipart::new(upload);
        let (mut hash, mut size) = (Sha1::new(), 0u64);
        while let Some(piece) = pieces.next().await {
            let bytes = match piece {
                Ok(bytes) => bytes,
                Err(error) => {
                    let _ = writer.abort().await;
                    return Err(refused(error).unwrap_or_else(|error| {
                        ApiError::Internal(format!("reading what {key} stores: {error}"))
                    }));
                }
            };
            if let Err(error) = writer.wait_for_capacity(AT_ONCE).await {
                return Err(failed(error));
            }
            hash.update(&bytes);
            size += bytes.len() as u64;
            writer.put(bytes);
        }
        writer.finish().await.map_err(failed)?;
        self.remember(key, |known| known.size = Some(size));
        let sha1 = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Ok(Saved { size, sha1 })
    }
}
