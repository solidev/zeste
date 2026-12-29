//! A part of a multipart body ([`Part`]): its names and type, its bytes as
//! they come, written to a file without being held ([`Part::save_to`]).

use std::path::{Path, PathBuf};

use sha1::{Digest, Sha1};
use tokio::io::AsyncWriteExt as _;

use super::Refusals;
use crate::call::Bytes;
use crate::error::ApiError;

/// A part of the body [`Uploads`](super::Uploads) reads: a file, or a
/// text field. Its bytes are read once, as they come.
pub struct Part {
    field: multer::Field<'static>,
    refusals: Refusals,
}

/// What a part written somewhere was: its size, and its content's SHA-1
/// (hex), what an upload's key is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// Its size, in bytes.
    pub size: u64,
    /// The SHA-1 of its content, in hex.
    pub sha1: String,
}

impl Part {
    pub(super) fn new(field: multer::Field<'static>, refusals: Refusals) -> Part {
        Part { field, refusals }
    }

    /// Its name in the form (`scans`); empty when it has none.
    pub fn name(&self) -> &str {
        self.field.name().unwrap_or("")
    }

    /// The file's name, as the client sent it (`../../etc/passwd` is
    /// possible): `None` for a text field.
    pub fn file_name(&self) -> Option<&str> {
        self.field.file_name()
    }

    /// The file's name without its path, and without what a path or a URL
    /// would read wrongly, as an upload's key has it (`Gare de Lyon.png`
    /// is `Gare_de_Lyon.png`): `None` for a text field.
    pub fn safe_file_name(&self) -> Option<String> {
        self.file_name().map(crate::files::clean_name)
    }

    /// Its media type, when the client said it.
    pub fn content_type(&self) -> Option<String> {
        self.field.content_type().map(ToString::to_string)
    }

    /// The next bytes of its content, as they come; `None` at its end.
    pub async fn chunk(&mut self) -> Result<Option<Bytes>, ApiError> {
        self.field
            .chunk()
            .await
            .map_err(|error| self.refusals.of(error))
    }

    /// Its content as text: for a text field (`note`), small.
    pub async fn text(self) -> Result<String, ApiError> {
        let Part { field, refusals } = self;
        field.text().await.map_err(|error| refusals.of(error))
    }

    /// Writes its content to the file `path` as it comes: under a
    /// temporary name beside it, renamed at the end, removed on an error
    /// (a body past its limit, a client gone). A file at `path` is
    /// replaced; the folder is made if needed.
    pub async fn save_to(mut self, path: impl AsRef<Path>) -> Result<Saved, ApiError> {
        let path = path.as_ref();
        let temporary = temporary(path);
        match self.written(path, &temporary).await {
            Ok(saved) => Ok(saved),
            Err(error) => {
                let _ = tokio::fs::remove_file(&temporary).await;
                Err(error)
            }
        }
    }

    async fn written(&mut self, path: &Path, temporary: &Path) -> Result<Saved, ApiError> {
        let failed =
            |e: std::io::Error| ApiError::Internal(format!("writing {}: {e}", path.display()));
        if let Some(folder) = path.parent() {
            tokio::fs::create_dir_all(folder).await.map_err(failed)?;
        }
        let mut file = tokio::fs::File::create(temporary).await.map_err(failed)?;
        let (mut hash, mut size) = (Sha1::new(), 0u64);
        while let Some(bytes) = self.chunk().await? {
            hash.update(&bytes);
            size += bytes.len() as u64;
            file.write_all(&bytes).await.map_err(failed)?;
        }
        file.flush().await.map_err(failed)?;
        drop(file);
        tokio::fs::rename(temporary, path).await.map_err(failed)?;
        Ok(Saved {
            size,
            sha1: crate::files::hex(&hash.finalize()),
        })
    }

    /// Writes its content to the application's storage under `key` as it
    /// comes ([`Files::put_stream`](crate::files::Files::put_stream)):
    /// `part.save(storage, &format!("scans/{name}"))`. The key is the
    /// caller's; the content's SHA-1 is given back once stored.
    pub async fn save<F: crate::files::Files + ?Sized>(
        self,
        files: &F,
        key: &str,
    ) -> Result<Saved, ApiError> {
        let content_type = self.content_type();
        files
            .put_stream(key, self.into_pieces(), content_type.as_deref())
            .await
    }

    /// Its content as a stream of pieces, for what writes it elsewhere (a
    /// storage's [`put_stream`](crate::files::Files::put_stream)): a body
    /// past its limit ends it with an error.
    pub fn into_pieces(self) -> crate::call::Pieces {
        let pieces = futures_util::stream::unfold(Some(self), |part| async move {
            let mut part = part?;
            match part.chunk().await {
                Ok(Some(bytes)) => Some((Ok(bytes), Some(part))),
                Ok(None) => None,
                Err(error) => Some((Err(std::io::Error::other(Refused(error))), None)),
            }
        });
        Box::pin(pieces)
    }
}

/// An error of the body, carried through a stream of pieces: what
/// [`refused`] finds again.
#[derive(Debug)]
pub(crate) struct Refused(pub(crate) ApiError);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the body was refused: {:?}", self.0)
    }
}

impl std::error::Error for Refused {}

/// The refusal of the body an error of a stream of pieces carries (a
/// `413`, a form that does not read); the error itself otherwise.
pub fn refused(error: std::io::Error) -> Result<ApiError, std::io::Error> {
    if !error.get_ref().is_some_and(|inner| inner.is::<Refused>()) {
        return Err(error);
    }
    let kind = error.kind();
    match error.into_inner().map(|inner| inner.downcast::<Refused>()) {
        Some(Ok(refused)) => Ok(refused.0),
        Some(Err(inner)) => Err(std::io::Error::other(inner)),
        None => Err(std::io::Error::from(kind)),
    }
}

/// A name beside `path` no other write takes: `.name.part-<pid>-<n>`.
fn temporary(path: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let name = format!(
        ".{}.part-{}-{n}",
        name.unwrap_or_default(),
        std::process::id()
    );
    path.with_file_name(name)
}
