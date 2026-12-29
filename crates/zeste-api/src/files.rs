//! Files in requests and answers.
//!
//! - **In an answer**, a [`File`] column is
//!   `{"url", "name", "size"}`: told by the application's [`Files`]
//!   service (a storage plugin gives one), with [`serialize`].
//! - **In a request**, a file is an [`Upload`]: a part of a form
//!   (`multipart/form-data`), or, in JSON, an object
//!   `{"name": "plan.pdf", "type": "application/pdf", "content": "<base64>"}`.
//!   An input field of type `Upload` writes the file's key in the column
//!   (`<sha1[..2]>/<sha1[2..]>/<name>`, Django's layout without its
//!   folder), and the pipeline stores the file before the write. The same
//!   content is stored once.
//!
//! A form's other values are text: a field that is not text takes the
//! value the text is in JSON (`12`, `true`), and an empty text is null for
//! a field that can be.

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use base64::Engine;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};
pub use zeste_db::types::Described;
use zeste_db::types::File;
use zeste_query::{Expr, Operand, Value as SqlValue};

use crate::auth::{BoxFuture, Ctx};
use crate::error::ApiError;

/// What a storage does for the pipeline.
pub trait Files: Send + Sync + 'static {
    /// Its URL (none for a private file) and its size, when known without
    /// asking the storage.
    fn describe(&self, key: &str) -> Option<(Option<String>, Option<u64>)>;
    /// Asks the storage what `describe` did not know.
    fn fetch<'a>(&'a self, keys: Vec<String>) -> BoxFuture<'a, ()>;
    /// The content of the file `key`; `None` when there is none.
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<Vec<u8>>, ApiError>>;
    /// Stores a file under `key`.
    fn put<'a>(
        &'a self,
        key: &'a str,
        bytes: &'a [u8],
        content_type: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>>;
    /// The file `key` answered for `request`, named `filename` (with
    /// `attachment` when it is to be saved rather than shown): streamed,
    /// its `Range` (`206`), `If-None-Match` and `If-Modified-Since`
    /// (`304`) honored; a 404 when it is not stored. What an action's
    /// [`Download::stored`](crate::Download::stored) answers.
    fn download_for<'a>(
        &'a self,
        request: &'a crate::call::Request,
        key: &'a str,
        filename: &'a str,
        attachment: bool,
    ) -> BoxFuture<'a, crate::call::Answer>;
    /// Stores `pieces` under `key` as they come, never held whole (an
    /// upload read with [`Uploads`](crate::Uploads)): written in parts,
    /// the file there only once whole, nothing left of it on an error.
    /// Its size and SHA-1, once stored.
    fn put_stream<'a>(
        &'a self,
        key: &'a str,
        pieces: crate::call::Pieces,
        content_type: Option<&'a str>,
    ) -> BoxFuture<'a, Result<crate::uploads::Saved, ApiError>>;
}

/// The application's [`Files`], as a service.
#[derive(Clone)]
pub struct FilesService(pub Arc<dyn Files>);

struct Describer(Arc<dyn Files>);

impl zeste_db::files::Describe for Describer {
    fn describe(&self, key: &str) -> Option<(Option<String>, Option<u64>)> {
        self.0.describe(key)
    }
}

/// Writes `value` as JSON, its files told by the application's storage:
/// what it does not know is fetched, and the value written again.
pub async fn serialize<T: Serialize + Send>(ctx: &Ctx, value: T) -> Result<Vec<u8>, ApiError> {
    let Some(FilesService(files)) = ctx.service::<FilesService>() else {
        return write(&value);
    };
    let describer: Arc<dyn zeste_db::files::Describe + Send + Sync> =
        Arc::new(Describer(files.clone()));
    let (out, missing) = zeste_db::files::describing(describer.clone(), || write(&value));
    if missing.is_empty() {
        return out;
    }
    files.fetch(missing).await;
    zeste_db::files::describing(describer, || write(&value)).0
}

/// `value` as a JSON value, its files told as [`serialize`] tells them:
/// what an action answers.
pub async fn to_value<T: Serialize + Send>(
    ctx: &Ctx,
    value: T,
) -> Result<serde_json::Value, ApiError> {
    let json =
        |value: &T| serde_json::to_value(value).map_err(|e| ApiError::Internal(e.to_string()));
    let Some(FilesService(files)) = ctx.service::<FilesService>() else {
        return json(&value);
    };
    let describer: Arc<dyn zeste_db::files::Describe + Send + Sync> =
        Arc::new(Describer(files.clone()));
    let (out, missing) = zeste_db::files::describing(describer.clone(), || json(&value));
    if missing.is_empty() {
        return out;
    }
    files.fetch(missing).await;
    zeste_db::files::describing(describer, || json(&value)).0
}

/// `value` as JSON with its files told, as far as the storage's
/// remembered answers go, and the keys it must be asked for: synchronous,
/// so that a caller holds no borrow of `value` across the asking
/// ([`ask`]), then calls it again.
pub fn to_json<T: Serialize>(ctx: &Ctx, value: &T) -> (Result<Value, ApiError>, Vec<String>) {
    let to_value = || serde_json::to_value(value).map_err(|e| ApiError::Internal(e.to_string()));
    let Some(FilesService(files)) = ctx.service::<FilesService>() else {
        return (to_value(), Vec::new());
    };
    let describer: Arc<dyn zeste_db::files::Describe + Send + Sync> =
        Arc::new(Describer(files.clone()));
    zeste_db::files::describing(describer, to_value)
}

/// Asks the storage what [`to_json`] did not know.
pub async fn ask(ctx: &Ctx, keys: Vec<String>) {
    if let Some(FilesService(files)) = ctx.service::<FilesService>()
        && !keys.is_empty()
    {
        files.clone().fetch(keys).await;
    }
}

fn write<T: Serialize>(value: &T) -> Result<Vec<u8>, ApiError> {
    serde_json::to_vec(value).map_err(|e| ApiError::Internal(e.to_string()))
}

/// A file sent by a client.
#[derive(Clone)]
pub struct Upload {
    /// Its name, as the client sent it, cleaned for a key.
    pub name: String,
    /// Its media type, when the client said it.
    pub content_type: Option<String>,
    /// Its content.
    pub bytes: Arc<Vec<u8>>,
    key: String,
}

impl std::fmt::Debug for Upload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Upload")
            .field("name", &self.name)
            .field("content_type", &self.content_type)
            .field("size", &self.bytes.len())
            .finish()
    }
}

impl Upload {
    /// A file sent as `name`: its key made from its content's hash and its
    /// name (`ab/cdef…/name.pdf`), so that one file sent twice is stored once.
    pub fn new(name: &str, content_type: Option<&str>, bytes: Vec<u8>) -> Upload {
        let name = clean_name(name);
        let hash = hex(&Sha1::digest(&bytes));
        Upload {
            key: format!("{}/{}/{name}", &hash[..2], &hash[2..]),
            name,
            content_type: content_type.map(str::to_owned),
            bytes: Arc::new(bytes),
        }
    }

    /// The key it is stored under.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The same file, stored in the folder `dir` (`stations/ab/…/name`).
    pub fn in_dir(mut self, dir: &str) -> Upload {
        let dir = dir.trim_matches('/');
        if !dir.is_empty() {
            self.key = format!("{dir}/{}", self.key);
        }
        self
    }

    /// Its size, in bytes.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// The column's value.
    pub fn file(&self) -> File {
        File::new(self.key.clone())
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The name without a path, and without what a path or a URL would read
/// wrongly.
pub(crate) fn clean_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("");
    let name: String = name
        .chars()
        .map(|c| match c {
            c if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') => c,
            _ => '_',
        })
        .collect();
    let name = name.trim_start_matches('.');
    match name.is_empty() {
        true => "file".to_owned(),
        false => name.chars().take(100).collect(),
    }
}

thread_local! {
    /// The uploads of the body being read: stored after it is read.
    static UPLOADS: RefCell<Vec<Upload>> = const { RefCell::new(Vec::new()) };
    /// The body being read is a form: its values are text.
    static FORM: Cell<bool> = const { Cell::new(false) };
}

/// Reads a body with `parse` (synchronous), and gives the files it holds.
pub(crate) fn reading<T>(form: bool, parse: impl FnOnce() -> T) -> (T, Vec<Upload>) {
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            FORM.with(|f| f.set(false));
            UPLOADS.with(|u| u.borrow_mut().clear());
        }
    }
    UPLOADS.with(|u| u.borrow_mut().clear());
    FORM.with(|f| f.set(form));
    let guard = Guard;
    let out = parse();
    let uploads = UPLOADS.with(|u| std::mem::take(&mut *u.borrow_mut()));
    drop(guard);
    (out, uploads)
}

/// Is the body being read a form?
pub(crate) fn is_form() -> bool {
    FORM.with(Cell::get)
}

/// Stores the files of a body, before the write that names them.
pub(crate) async fn store(ctx: &Ctx, uploads: &[Upload]) -> Result<(), ApiError> {
    if uploads.is_empty() {
        return Ok(());
    }
    let Some(FilesService(files)) = ctx.service::<FilesService>() else {
        return Err(ApiError::Internal(
            "a file was sent, and the application has no storage".to_owned(),
        ));
    };
    for upload in uploads {
        files
            .put(upload.key(), &upload.bytes, upload.content_type.as_deref())
            .await?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Sent {
    name: String,
    #[serde(rename = "type", default)]
    content_type: Option<String>,
    content: String,
}

impl<'de> Deserialize<'de> for Upload {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let sent = Sent::deserialize(deserializer)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(sent.content.as_bytes())
            .map_err(|_| {
                serde::de::Error::custom(format!(
                    "{}a file's content is base64",
                    zeste_query::FOR_THE_CLIENT
                ))
            })?;
        let upload = Upload::new(&sent.name, sent.content_type.as_deref(), bytes);
        UPLOADS.with(|u| u.borrow_mut().push(upload.clone()));
        Ok(upload)
    }
}

/// The upload just read, stored in the folder `folder`: what an input
/// field's `#[input(folder = "…")]` does. The body's list of uploads (what
/// is stored before the write) names it in the folder too.
pub fn in_folder(upload: Upload, folder: &str) -> Upload {
    let moved = upload.clone().in_dir(folder);
    UPLOADS.with(|u| {
        for sent in u.borrow_mut().iter_mut() {
            if sent.key == upload.key {
                *sent = moved.clone();
            }
        }
    });
    moved
}

impl Operand<File> for Upload {
    type Null = zeste_query::NotNull;
    fn into_expr(self) -> Expr {
        Expr::Lit(SqlValue::Text(self.key))
    }
}

/// Reads a form with files into the body's JSON: a text part is a string,
/// a file part an object an [`Upload`] reads.
pub fn multipart(content_type: &str, body: &[u8]) -> Result<Value, ApiError> {
    use crate::Msg;
    let bad = |problem: Msg| {
        let problem = Box::new(problem.into());
        ApiError::BadRequest(Msg::InvalidForm { problem }.into())
    };
    let boundary = content_type
        .split(';')
        .filter_map(|part| part.trim().strip_prefix("boundary="))
        .next()
        .map(|b| b.trim_matches('"'))
        .ok_or_else(|| bad(Msg::FormBoundary))?;
    let delimiter = format!("--{boundary}").into_bytes();
    let mut fields = Map::new();
    let mut rest = body;
    // Up to the first delimiter: a preamble, ignored.
    let start = find(rest, &delimiter).ok_or_else(|| bad(Msg::FormNoPart))?;
    rest = &rest[start + delimiter.len()..];
    loop {
        if rest.starts_with(b"--") {
            break;
        }
        rest = rest
            .strip_prefix(b"\r\n")
            .ok_or_else(|| bad(Msg::FormLine))?;
        let end = find(rest, b"\r\n\r\n").ok_or_else(|| bad(Msg::FormHeaders))?;
        let headers = std::str::from_utf8(&rest[..end]).map_err(|_| bad(Msg::FormHeaders))?;
        rest = &rest[end + 4..];
        let mut closing = b"\r\n".to_vec();
        closing.extend_from_slice(&delimiter);
        let end = find(rest, &closing).ok_or_else(|| bad(Msg::FormEnd))?;
        let content = &rest[..end];
        rest = &rest[end + closing.len()..];

        let (mut name, mut filename, mut kind) = (None, None, None);
        for line in headers.split("\r\n") {
            let Some((header, value)) = line.split_once(':') else {
                continue;
            };
            match header.trim().to_ascii_lowercase().as_str() {
                "content-disposition" => {
                    for param in value.split(';').skip(1) {
                        if let Some((key, value)) = param.trim().split_once('=') {
                            let value = value.trim().trim_matches('"').to_owned();
                            match key.trim() {
                                "name" => name = Some(value),
                                "filename" => filename = Some(value),
                                _ => {}
                            }
                        }
                    }
                }
                "content-type" => kind = Some(value.trim().to_owned()),
                _ => {}
            }
        }
        let name = name.ok_or_else(|| bad(Msg::FormNameless))?;
        let value = match filename {
            Some(filename) => serde_json::json!({
                "name": filename,
                "type": kind,
                "content": base64::engine::general_purpose::STANDARD.encode(content),
            }),
            None => {
                Value::String(String::from_utf8(content.to_vec()).map_err(|_| bad(Msg::FormUtf8))?)
            }
        };
        // A name sent several times: a list, as a urlencoded form's.
        crate::form_body::push(&mut fields, &name, value);
    }
    Ok(Value::Object(fields))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}
