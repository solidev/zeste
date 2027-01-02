//! The files of a [`Storage`](super::Storage), by key: stored, read,
//! deleted, listed, found by name, answered as a download; the size of a
//! key remembered once known (`remember`).

use object_store::path::Path as Key;
use object_store::{ObjectStore, ObjectStoreExt, PutPayload};
use zeste::db::locks::Held as _;

use super::sending::Asking;
use super::{Known, REMEMBERED, Storage};
use zeste::api::{Answer, ApiError};

impl Storage {
    pub(super) fn key(key: &str) -> Result<Key, ApiError> {
        Key::parse(key).map_err(|_| {
            let key = key.to_owned();
            ApiError::BadRequest(zeste::api::Msg::FileKey { key }.into())
        })
    }

    /// Stores `bytes` under `key`.
    pub async fn put(&self, key: &str, bytes: &[u8]) -> Result<(), ApiError> {
        self.say_where();
        self.inner
            .store
            .put(&Self::key(key)?, PutPayload::from(bytes.to_vec()))
            .await
            .map_err(|e| ApiError::Internal(format!("storing {key}: {e}")))?;
        self.remember(key, |known| known.size = Some(bytes.len() as u64));
        Ok(())
    }

    /// The content of `key`; `None` when there is no such file.
    pub async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, ApiError> {
        match self.inner.store.get(&Self::key(key)?).await {
            Ok(got) => Ok(Some(
                got.bytes()
                    .await
                    .map_err(|e| ApiError::Internal(e.to_string()))?
                    .to_vec(),
            )),
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(ApiError::Internal(format!("reading {key}: {e}"))),
        }
    }

    /// Deletes the file `key`, and forgets what was known of it.
    pub async fn delete(&self, key: &str) -> Result<(), ApiError> {
        self.inner
            .store
            .delete(&Self::key(key)?)
            .await
            .map_err(|e| ApiError::Internal(format!("deleting {key}: {e}")))?;
        self.inner.known.held().remove(key);
        Ok(())
    }

    /// The key of the file of `folder` named `stem` with any type
    /// (`gare` finds `gare.jpg`); the first, in order, when there are
    /// several.
    pub async fn named(&self, folder: &str, stem: &str) -> Result<Option<String>, ApiError> {
        let folder = match folder.is_empty() {
            true => None,
            false => Some(Self::key(folder)?),
        };
        let listed = self
            .inner
            .store
            .list_with_delimiter(folder.as_ref())
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
        let mut found: Vec<String> = listed
            .objects
            .into_iter()
            .map(|meta| meta.location.to_string())
            .filter(|key| {
                let name = key.rsplit('/').next().unwrap_or("");
                name.rsplit_once('.').is_some_and(|(s, _)| s == stem)
            })
            .collect();
        found.sort();
        Ok(found.into_iter().next())
    }

    /// Does the storage answer? A key that is not there is an answer.
    pub async fn check(&self) -> Result<Option<String>, String> {
        let key = Key::from("zeste-health-check");
        match self.inner.store.head(&key).await {
            Ok(_) | Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Every key, below `prefix` when given.
    pub async fn keys(&self, prefix: Option<&str>) -> Result<Vec<String>, ApiError> {
        use futures_util::StreamExt;

        let prefix = prefix.map(Self::key).transpose()?;
        let mut listed = self.inner.store.list(prefix.as_ref());
        let mut keys = Vec::new();
        while let Some(meta) = listed.next().await {
            let meta = meta.map_err(|e| ApiError::Internal(e.to_string()))?;
            keys.push(meta.location.to_string());
        }
        Ok(keys)
    }

    /// Stores `bytes` as a file named `name` (in `folder` when given), with
    /// the keys an upload gets (the content's SHA-1, then the name), and
    /// answers it as a column holds it: what an action that makes a file
    /// (a workbook, a print) keeps in a row of its own.
    pub async fn store(
        &self,
        folder: Option<&str>,
        name: &str,
        bytes: Vec<u8>,
    ) -> Result<zeste::db::types::File, ApiError> {
        let upload = zeste::api::files::Upload::new(name, None, bytes);
        let upload = match folder {
            Some(folder) => upload.in_dir(folder),
            None => upload,
        };
        self.put(upload.key(), &upload.bytes).await?;
        Ok(upload.file())
    }

    /// The stored file `key` answered as a download named `filename`
    /// (`Content-Disposition`, with `attachment` when it is to be saved
    /// rather than shown), for a route that decided the request may have
    /// it: a link with a code, a user's own file.
    ///
    /// Handed to the web server when [`Storage::accel_redirect`] is set
    /// (the application does not read the file); otherwise streamed, never
    /// held whole, with its `ETag` and `Last-Modified`. A key that is not
    /// stored is a 404. [`Storage::download_for`] also honors the
    /// request's `Range` and `If-None-Match`.
    ///
    /// Its 404 is in English: a route of the application's writes it in
    /// the request's language with `call.error(&ApiError::NotFound)`, and
    /// an action answering a [`Download`](zeste::api::Download) has it so.
    pub async fn download(&self, key: &str, filename: &str, attachment: bool) -> Answer {
        self.downloaded(Asking::default(), key, filename, attachment)
            .await
            .unwrap_or_else(|e| Answer::error(&e))
    }

    /// The download, or its error (a key not stored: a 404) for the
    /// caller to write in its request's language.
    pub(super) async fn downloaded(
        &self,
        asking: Asking<'_>,
        key: &str,
        filename: &str,
        attachment: bool,
    ) -> Result<Answer, ApiError> {
        // The name as a quoted string: its quotes and backslashes escaped.
        let quoted = filename.replace('\\', "\\\\").replace('"', "\\\"");
        let disposition = match attachment {
            true => format!("attachment; filename=\"{quoted}\""),
            false => format!("inline; filename=\"{quoted}\""),
        };
        if let Some(path) = &self.inner.accel {
            let mut answer = Answer::new(200);
            answer.set_header("content-type", content_type(filename));
            answer.set_header("content-disposition", disposition);
            answer.set_header("x-accel-redirect", format!("{path}{key}"));
            return Ok(answer);
        }
        let sent = self.sent(asking, key, content_type(filename)).await?;
        let mut answer = sent.ok_or(ApiError::NotFound)?;
        answer.set_header("content-disposition", disposition);
        Ok(answer)
    }

    /// Changes what is known of `key` (its size, its signed address); past
    /// 100,000 keys, what is known is forgotten and learned again.
    pub(super) fn remember(&self, key: &str, change: impl FnOnce(&mut Known)) {
        let mut known = self.inner.known.held();
        if known.len() >= REMEMBERED && !known.contains_key(key) {
            known.clear();
        }
        change(known.entry(key.to_owned()).or_default());
    }
}

/// The type of a file, from its name: what a local folder is served with.
pub(super) fn content_type(key: &str) -> &'static str {
    let extension = key.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "json" => "application/json",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}
