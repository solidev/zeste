//! What an action reads and answers besides JSON ([`Transfer`]): a file
//! it answers ([`FileAnswer`], `Result<Download, ApiError>`), its body's
//! limit; written by the `#[actions]` macro for the routes, the OpenAPI
//! document and `zeste check`.

/// What an action reads and answers besides JSON: nothing by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Transfer {
    /// It answers a file ([`Download`](crate::Download)).
    pub file: Option<FileAnswer>,
    /// The largest body it reads, in bytes (`body_limit = "2 GiB"`): the
    /// application's `ZESTE_BODY_LIMIT` when it says none.
    pub body_limit: Option<u64>,
    /// It reads its body as it comes ([`Uploads`](crate::Uploads)), the
    /// parts its `parts(..)` names: the adapters leave it unread.
    pub uploads: Option<Parts>,
}

/// The parts an [`Uploads`](crate::Uploads) action reads
/// (`#[action(POST, parts(scans = "files", note = "text"))]`): what the
/// document says of its body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parts {
    /// `parts(*)`: any part, files.
    Any,
    /// These, by their names.
    Named(&'static [FormPart]),
}

/// A part an [`Uploads`](crate::Uploads) action names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormPart {
    /// Its name in the form.
    pub name: &'static str,
    /// What it holds.
    pub kind: PartKind,
}

/// What a part holds: `"file"`, `"files"` (several parts of that name),
/// `"text"`, `"texts"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// A file.
    File,
    /// Files, each a part of that name.
    Files,
    /// A text.
    Text,
    /// Texts, each a part of that name.
    Texts,
}

/// An action that answers a file (`Result<Download, ApiError>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileAnswer {
    /// The file's type, as `#[action(.., file = "application/pdf")]`
    /// says it (a range, `image/*`, allowed); `None` when it says none:
    /// `application/octet-stream` in the document.
    pub media_type: Option<&'static str>,
    /// Its function names `Download::stored`: it answers a file of the
    /// application's storage, which `zeste check` wants installed.
    pub stored: bool,
}

impl FileAnswer {
    /// The type the OpenAPI document says: the declared one, or
    /// `application/octet-stream`.
    pub fn documented(&self) -> &'static str {
        self.media_type.unwrap_or(crate::download::OCTET_STREAM)
    }
}
