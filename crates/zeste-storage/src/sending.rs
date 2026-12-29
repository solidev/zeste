//! Files sent without holding them: streamed from the store, a range of
//! them (`206`), or nothing when the client's copy is current (`304`).
//! What [`Storage::download`], [`Storage::download_for`] and the served
//! path (`/media/…`) answer.

use std::ops::Range;

use futures_util::TryStreamExt as _;
use jiff::Timestamp;
use object_store::path::Path as Key;
use object_store::{GetOptions, GetRange, ObjectMeta, ObjectStore, ObjectStoreExt};

use super::Storage;
use super::ranges::{self, Asked};
use zeste::api::{Answer, ApiError, Pieces, Request};

/// What a file is sent with: the request's headers, or none (a download
/// asked by code).
#[derive(Clone, Copy, Default)]
pub(super) struct Asking<'a> {
    request: Option<&'a Request>,
}

impl<'a> Asking<'a> {
    pub(super) fn of(request: &'a Request) -> Asking<'a> {
        Asking {
            request: Some(request),
        }
    }

    fn header(&self, name: &str) -> Option<&'a str> {
        self.request.and_then(|request| request.header(name))
    }
}

/// When a file was last changed, to the second, as HTTP says it. (The store
/// still says it with chrono's type: only here.)
fn last_modified(meta: &ObjectMeta) -> Timestamp {
    Timestamp::from_second(meta.last_modified.timestamp()).unwrap_or_default()
}

impl Storage {
    /// The content of `key` as it is read, in pieces, never held whole;
    /// `None` when there is no such file. For code that reads a large
    /// file (a PDF's text, page by page) or sends it on.
    pub async fn stream(&self, key: &str) -> Result<Option<Pieces>, ApiError> {
        let options = GetOptions::default();
        Ok(self.got(key, options).await?.map(|(pieces, _)| pieces))
    }

    /// Bytes `range` of `key` (its end excluded; a range beyond the end
    /// stops there); `None` when there is no such file. A range that
    /// starts beyond the end is an error.
    pub async fn get_range(
        &self,
        key: &str,
        range: Range<u64>,
    ) -> Result<Option<Vec<u8>>, ApiError> {
        match self.inner.store.get_range(&Self::key(key)?, range).await {
            Ok(bytes) => Ok(Some(bytes.to_vec())),
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(ApiError::Internal(format!("reading {key}: {e}"))),
        }
    }

    /// [`Storage::download`] for a request: its `Range` (one range, `206`;
    /// outside the file, `416`), its `If-None-Match` and
    /// `If-Modified-Since` (`304`) honored.
    pub async fn download_for(
        &self,
        request: &Request,
        key: &str,
        filename: &str,
        attachment: bool,
    ) -> Answer {
        self.found(request, key, filename, attachment)
            .await
            .unwrap_or_else(|e| Answer::error(&e))
    }

    /// [`Storage::download_for`], its error given back (a key not stored:
    /// a 404), for the route to write in the request's language.
    pub(super) async fn found(
        &self,
        request: &Request,
        key: &str,
        filename: &str,
        attachment: bool,
    ) -> Result<Answer, ApiError> {
        self.downloaded(Asking::of(request), key, filename, attachment)
            .await
    }

    /// The answer of the file `key`, typed `content_type`: streamed, with
    /// its `ETag`, `Last-Modified`, `Accept-Ranges` and length; a range of
    /// it, or a `304`, as `asking` asks. `None` when there is no such file.
    pub(super) async fn sent(
        &self,
        asking: Asking<'_>,
        key: &str,
        content_type: &str,
    ) -> Result<Option<Answer>, ApiError> {
        let Some(meta) = self.head(key).await? else {
            return Ok(None);
        };
        let etag = ranges::etag_of(key, meta.e_tag.as_deref());
        let changed = last_modified(&meta);
        let modified = ranges::http_date(changed);
        let mut answer = Answer::new(200);
        answer.set_header("accept-ranges", "bytes");
        answer.set_header("last-modified", &modified);
        if let Some(etag) = &etag {
            answer.set_header("etag", etag);
        }
        let current = ranges::not_modified(
            asking.header("if-none-match"),
            asking.header("if-modified-since"),
            etag.as_deref(),
            changed,
        );
        if current {
            answer.status = 304;
            return Ok(Some(answer));
        }
        let size = meta.size;
        let part = ranges::asked(
            asking.header("range"),
            asking.header("if-range"),
            etag.as_deref(),
            &modified,
            size,
        );
        let (range, length) = match part {
            Asked::Outside => {
                answer.status = 416;
                answer.set_header("content-range", format!("bytes */{size}"));
                return Ok(Some(answer));
            }
            Asked::Whole => (None, size),
            Asked::Part(first, last) => {
                answer.status = 206;
                answer.set_header("content-range", format!("bytes {first}-{last}/{size}"));
                (Some(GetRange::Bounded(first..last + 1)), last + 1 - first)
            }
        };
        let options = GetOptions {
            range,
            ..GetOptions::default()
        };
        let Some((pieces, _)) = self.got(key, options).await? else {
            return Ok(None);
        };
        let mut streamed = Answer::streamed(answer.status, content_type, pieces);
        streamed.headers.extend(answer.headers);
        streamed.set_header("content-length", length.to_string());
        Ok(Some(streamed))
    }

    /// What the store knows of `key`; `None` when it is not there.
    async fn head(&self, key: &str) -> Result<Option<ObjectMeta>, ApiError> {
        match self.inner.store.head(&Self::key(key)?).await {
            Ok(meta) => Ok(Some(meta)),
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(ApiError::Internal(format!("reading {key}: {e}"))),
        }
    }

    /// The pieces of `key` as `options` asks, and what the store knows of
    /// it; `None` when it is not there.
    async fn got(
        &self,
        key: &str,
        options: GetOptions,
    ) -> Result<Option<(Pieces, ObjectMeta)>, ApiError> {
        let location: Key = Self::key(key)?;
        match self.inner.store.get_opts(&location, options).await {
            Ok(got) => {
                let meta = got.meta.clone();
                let name = key.to_owned();
                let pieces = got
                    .into_stream()
                    .map_err(move |e| std::io::Error::other(format!("reading {name}: {e}")));
                Ok(Some((Box::pin(pieces), meta)))
            }
            Err(object_store::Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(ApiError::Internal(format!("reading {key}: {e}"))),
        }
    }
}
