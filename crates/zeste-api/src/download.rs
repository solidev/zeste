//! A file answered by an action: `Result<Download, ApiError>`.
//!
//! ```ignore
//! # // from: examples/services/src/projects/files.rs#download
//! #[actions(set = Exports)]
//! impl ProjectResource {
//!     /// A file made from the project: `GET /projects/{id}/exports/index.txt`.
//!     #[action(GET, path = "exports/{name}", file = "text/plain")]
//!     pub async fn export(project: Project, #[path] name: String) -> Result<Download, ApiError> {
//!         let key = export_key(&project, &name)?;
//!         // Kept an hour by the user's browser, by no proxy.
//!         let kept = Cache::private(Duration::from_secs(3600));
//!         let file = Download::stored(key).cache(kept);
//!         Ok(file.named(&name).attachment())
//!     }
//! }
//! ```
//!
//! The action's rules, its mode and its object are checked before it
//! runs, as for any action: a file of an object the user may not see is
//! a 404 before the storage is read. A [`Download`] is one of three:
//!
//! - [`Download::stored`]: a key of the application's storage (the
//!   [`Files`](crate::files::Files) service a storage plugin installs),
//!   streamed with its `Range` (`206`), `ETag` and `304` answered by the
//!   storage;
//! - [`Download::streamed`]: bytes the action makes as they are sent (a
//!   zip of exports), never held whole;
//! - [`Download::bytes`]: a small file made in memory.
//!
//! The handler keeps the download in the request's context
//! ([`answered`]); the pipeline, which has the request, answers it
//! (`answer`).

use serde::Serialize;
use serde_json::{Value, json};

mod headers;

pub use headers::{Cache, ZESTE_OWN};

use crate::auth::Ctx;
use crate::call::{Answer, Bytes, Pieces, Request};
use crate::error::ApiError;
use crate::files::FilesService;
use crate::openapi::{Components, JsonSchema};

/// The type of a file whose action says none.
pub const OCTET_STREAM: &str = "application/octet-stream";

/// What a file answer's schema carries to the document: its type
/// (`content`). Never left in a document.
pub const MARKER: &str = "x-zeste-file";

/// A file an action answers: see [the module](self).
pub struct Download {
    source: Source,
    name: Option<String>,
    attachment: bool,
    length: Option<u64>,
    /// The type the action declares (`file = "…"`): a stored file's
    /// answer has it, rather than the one its name suggests.
    declared: Option<&'static str>,
    /// Its `Cache-Control` ([`Download::cache`]).
    cache: Option<Cache>,
    /// The action's own headers ([`Download::header`]).
    headers: Vec<(String, String)>,
}

enum Source {
    Stored(String),
    Streamed(String, Pieces),
    Bytes(String, Vec<u8>),
}

impl Download {
    /// The file `key` of the application's storage. Its type is the
    /// action's (`file = "…"`), else its name's (`.pdf`).
    pub fn stored(key: impl Into<String>) -> Download {
        Download::of(Source::Stored(key.into()))
    }

    /// A file made as it is sent: `pieces`, in order, typed `content_type`.
    /// An error from `pieces` ends the body there (the client sees it cut
    /// short, the log says why).
    pub fn streamed(
        content_type: &str,
        pieces: impl futures_core::Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static,
    ) -> Download {
        Download::of(Source::Streamed(content_type.to_owned(), Box::pin(pieces)))
    }

    /// A small file made in memory.
    pub fn bytes(content_type: &str, bytes: Vec<u8>) -> Download {
        Download::of(Source::Bytes(content_type.to_owned(), bytes))
    }

    fn of(source: Source) -> Download {
        Download {
            source,
            name: None,
            attachment: false,
            length: None,
            declared: None,
            cache: None,
            headers: Vec::new(),
        }
    }

    /// Its name, as the client saves it (`Content-Disposition`); a stored
    /// file's is its key's last part by default.
    pub fn named(mut self, name: &str) -> Download {
        self.name = Some(name.to_owned());
        self
    }

    /// Saved by the browser rather than shown (`attachment`).
    pub fn attachment(mut self) -> Download {
        self.attachment = true;
        self
    }

    /// A streamed file's length, when it is known: sent as
    /// `Content-Length` (a browser then shows the progress).
    pub fn length(mut self, length: u64) -> Download {
        self.length = Some(length);
        self
    }

    /// Its `Content-Disposition`, when it has one to say.
    fn disposition(&self) -> Option<String> {
        let name = self.name.as_deref();
        if name.is_none() && !self.attachment {
            return None;
        }
        let kind = match self.attachment {
            true => "attachment",
            false => "inline",
        };
        Some(match name {
            Some(name) => format!("{kind}; filename=\"{}\"", quoted(name)),
            None => kind.to_owned(),
        })
    }
}

/// A name in a quoted string: its quotes and backslashes escaped.
fn quoted(name: &str) -> String {
    name.replace('\\', "\\\\").replace('"', "\\\"")
}

/// What a file action's handler does with its download: kept in the
/// request's context, with the type the action declares, for the
/// pipeline to answer ([`answer`]).
#[doc(hidden)]
pub fn answered(
    ctx: &Ctx,
    mut download: Download,
    declared: Option<&'static str>,
) -> Result<Value, ApiError> {
    download.declared = declared;
    ctx.keep_download(download);
    Ok(Value::Null)
}

/// The answer of `download`, for `request`: a stored file through the
/// application's storage (its ranges and `304`s), a stream, bytes; then
/// its cache and its own headers.
pub(crate) async fn answer(
    ctx: &Ctx,
    request: &Request,
    status: u16,
    mut download: Download,
) -> Result<Answer, ApiError> {
    let cache = download.cache.take();
    let headers = std::mem::take(&mut download.headers);
    let mut answer = made(ctx, request, status, download).await?;
    headers::finish(ctx, cache, headers, &mut answer);
    Ok(answer)
}

/// The answer of `download`'s file, as its source makes it.
async fn made(
    ctx: &Ctx,
    request: &Request,
    status: u16,
    download: Download,
) -> Result<Answer, ApiError> {
    let disposition = download.disposition();
    let mut answer = match download.source {
        Source::Stored(key) => {
            let asked = Asked {
                name: download.name,
                attachment: download.attachment,
                declared: download.declared,
            };
            return stored(ctx, request, &key, asked).await;
        }
        Source::Streamed(content_type, pieces) => {
            let mut answer = Answer::streamed(status, &content_type, pieces);
            if let Some(length) = download.length {
                answer.set_header("content-length", length.to_string());
            }
            answer
        }
        Source::Bytes(content_type, bytes) => {
            let mut answer = Answer::new(status);
            answer.set_header("content-type", content_type);
            answer.body = bytes;
            answer
        }
    };
    if let Some(disposition) = disposition {
        answer.set_header("content-disposition", disposition);
    }
    Ok(answer)
}

/// What a stored file is answered with besides its key.
struct Asked {
    name: Option<String>,
    attachment: bool,
    declared: Option<&'static str>,
}

/// A stored file, through the storage: a `500` said in the log when the
/// application has none.
async fn stored(ctx: &Ctx, request: &Request, key: &str, asked: Asked) -> Result<Answer, ApiError> {
    let Some(FilesService(files)) = ctx.service::<FilesService>() else {
        return Err(ApiError::Internal(format!(
            "an action answered the stored file `{key}` (`Download::stored`), and the \
             application has no storage: install one (`.with(zeste::storage::Storage::from_env()?)`)"
        )));
    };
    let last = key.rsplit('/').next().unwrap_or(key);
    let name = asked.name.as_deref().unwrap_or(last);
    let mut answer = files
        .download_for(request, key, name, asked.attachment)
        .await;
    // Not stored: the request's 404, in its language (the storage's is
    // English).
    if answer.status == 404 {
        return Err(ApiError::NotFound);
    }
    // The type the action declares, when it is one (not a range).
    if let Some(declared) = asked.declared.filter(|t| !t.contains('*'))
        && answer.is_success()
    {
        answer.set_header("content-type", declared);
    }
    Ok(answer)
}

/// Never serialized: an action answers a `Download` only as a file (its
/// return type written `Result<Download, ApiError>`), which `FILE` checks.
/// Written so that the sentence that says so is the only error.
impl Serialize for Download {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_unit()
    }
}

/// Its schema carries its type to the document ([`file_schema`]).
impl JsonSchema for Download {
    fn schema(_: &mut Components) -> Value {
        file_schema(OCTET_STREAM)
    }

    const FILE: bool = true;
}

/// What the document's function for a file action's answer gives: its
/// type, which [`content`](crate::openapi::content) reads.
#[doc(hidden)]
pub fn file_schema(media_type: &str) -> Value {
    json!({ MARKER: media_type })
}

/// The answer's `content` of a file action, typed `media_type`: a string
/// of bytes (3.1's `contentMediaType`; `format: binary` for older tools).
pub(crate) fn content(media_type: &str) -> Value {
    json!({
        media_type: {
            "schema": {
                "type": "string",
                "format": "binary",
                "contentMediaType": media_type,
            }
        }
    })
}

impl std::fmt::Debug for Download {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let source = match &self.source {
            Source::Stored(key) => format!("stored {key}"),
            Source::Streamed(content_type, _) => format!("streamed {content_type}"),
            Source::Bytes(content_type, bytes) => format!("{} bytes {content_type}", bytes.len()),
        };
        f.debug_struct("Download")
            .field("source", &source)
            .field("name", &self.name)
            .field("attachment", &self.attachment)
            .finish()
    }
}
