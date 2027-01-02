//! The storage in the application: its [`Files`](zeste::api::files::Files)
//! (a file's address and size for an answer, signed in S3), and its
//! installation (the health check, the served path `/media/…` with the
//! resized copies, the commands `storage-init` and `storage-orphans`).

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use object_store::ObjectStoreExt;
use object_store::path::Path as Key;
use zeste::db::locks::Held as _;

use super::Storage;
use super::objects::content_type;
use super::place::Place;
use super::sending::Asking;
use zeste::api::files::{Files, FilesService};
use zeste::api::{
    Answer, ApiError, BoxFuture, CommandError, CommandInput, Plugin, Request, Route, Setup,
};
use zeste::db::Db;

impl Files for Storage {
    fn describe(&self, key: &str) -> Option<(Option<String>, Option<u64>)> {
        let known = self.inner.known.held().get(key).cloned();
        // A private file has no address: a route that checks who asks
        // answers it (`download`).
        if self.is_private(key) {
            return Some((None, known.and_then(|k| k.size)));
        }
        let url = match self.signs() {
            true => known
                .as_ref()
                .and_then(|k| k.signed.clone())
                .filter(|(_, until)| *until > Instant::now())
                .map(|(url, _)| url)?,
            false => self.public_url(key)?,
        };
        Some((Some(url), known.and_then(|k| k.size)))
    }

    fn fetch<'a>(&'a self, keys: Vec<String>) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            for key in keys {
                let Ok(path) = Key::parse(&key) else {
                    continue;
                };
                match self.inner.store.head(&path).await {
                    Ok(meta) => self.remember(&key, |known| known.size = Some(meta.size)),
                    Err(error) => {
                        tracing::warn!(target: "zeste::storage", key, %error, "a file the database names is not in the storage");
                    }
                }
                #[cfg(feature = "s3")]
                if self.signs()
                    && let Some((s3, prefix)) = &self.inner.signer
                    && let Ok(full) = Key::parse(match prefix.is_empty() {
                        true => key.clone(),
                        false => format!("{prefix}/{key}"),
                    })
                {
                    use object_store::signer::Signer;

                    let expiry = self.inner.expiry;
                    if let Ok(url) = s3
                        .signed_url(object_store::signer::Method::GET, &full, expiry)
                        .await
                    {
                        // Given again well before it expires.
                        let until = Instant::now() + expiry / 2;
                        self.remember(&key, |known| known.signed = Some((url.to_string(), until)));
                    }
                }
            }
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<Vec<u8>>, ApiError>> {
        Box::pin(Storage::get(self, key))
    }

    fn put<'a>(
        &'a self,
        key: &'a str,
        bytes: &'a [u8],
        _content_type: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        Box::pin(Storage::put(self, key, bytes))
    }

    fn download_for<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        filename: &'a str,
        attachment: bool,
    ) -> BoxFuture<'a, Answer> {
        Box::pin(Storage::download_for(
            self, request, key, filename, attachment,
        ))
    }

    fn put_stream<'a>(
        &'a self,
        key: &'a str,
        pieces: zeste::api::Pieces,
        _content_type: Option<&'a str>,
    ) -> BoxFuture<'a, Result<zeste::api::uploads::Saved, ApiError>> {
        Box::pin(Storage::put_stream(self, key, pieces))
    }
}

impl Storage {
    pub(super) fn public_url(&self, key: &str) -> Option<String> {
        if let Some(base) = &self.inner.base_url {
            return Some(format!("{base}{key}"));
        }
        self.inner
            .serve
            .as_ref()
            .map(|path| format!("{path}/{key}"))
    }

    fn signs(&self) -> bool {
        #[cfg(feature = "s3")]
        return self.inner.signer.is_some() && self.public_url("").is_none();
        #[cfg(not(feature = "s3"))]
        false
    }

    /// Is `key` a resized copy, kept beside the images?
    fn is_copy(&self, key: &str) -> bool {
        match self.inner.sizes.as_ref().and_then(|s| s.alongside()) {
            Some(folder) => key.starts_with(&format!("{folder}/")),
            None => false,
        }
    }
}

impl Plugin for Storage {
    fn install(self, setup: &mut Setup<'_>) {
        let storage = self.clone();
        setup
            .variables(&[
                "ZESTE_STORAGE",
                "ZESTE_MEDIA_URL",
                "ZESTE_STORAGE_PRIVATE",
                "ZESTE_STORAGE_ACCEL",
                "ZESTE_STORAGE_SIGNING_KEY",
            ])
            .service(self.clone())
            .service(FilesService(Arc::new(self.clone())))
            .health("storage", move |_| {
                let storage = storage.clone();
                async move { storage.check().await }
            });
        if let Some(path) = &self.inner.serve {
            let storage = self.clone();
            let files = Route::get(&format!("{path}/*"), move |call| {
                let storage = storage.clone();
                async move {
                    let served = storage.served(&call.request, call.rest.clone()).await;
                    served.unwrap_or_else(|e| call.error(&e))
                }
            });
            setup.route(files.without_session());
        }
        if self.inner.signing.is_some() {
            let storage = self.clone();
            let path = format!("{}/*", self.inner.signed_path);
            let files = Route::get(&path, move |call| {
                let storage = storage.clone();
                async move {
                    let signed = storage.signed(&call.request, call.rest.clone()).await;
                    signed.unwrap_or_else(|e| call.error(&e))
                }
            });
            setup.route(files.without_session());
        }
        let storage = self.clone();
        setup.command(
            "storage-init",
            "make the bucket of the files when it is not there",
            move |_: CommandInput| {
                let storage = storage.clone();
                async move {
                    println!("{}", said(&storage.init().await?));
                    Ok(())
                }
            },
        );
        let storage = self;
        setup.command(
            "storage-orphans",
            "list the stored files no row names: --column table.column, once per column of files",
            move |cmd: CommandInput| {
                let storage = storage.clone();
                async move { storage.orphans(cmd).await }
            },
        );
    }
}

impl Storage {
    /// The served path's answer for `key` (the rest of the path): the
    /// file, streamed (a range of it, a `304`), or its resized copy, kept
    /// by the client for a year; a 404 for no key, a private file or a
    /// file not stored (written by the route in the request's language).
    async fn served(&self, request: &Request, key: Option<String>) -> Result<Answer, ApiError> {
        let key = key.ok_or(ApiError::NotFound)?;
        // A private file is never served here.
        if self.is_private(&key) {
            return Err(ApiError::NotFound);
        }
        let sent = self
            .sent(Asking::of(request), &key, content_type(&key))
            .await?;
        let mut answer = match sent {
            Some(answer) => answer,
            None => self.resized(&key).await?.ok_or(ApiError::NotFound)?,
        };
        // A key's content never changes.
        answer.set_header("cache-control", "public, max-age=31536000, immutable");
        Ok(answer)
    }

    /// A resized copy of an image ([`Storage::sizes`]), made when it is
    /// asked for; `None` when `key` names none.
    async fn resized(&self, key: &str) -> Result<Option<Answer>, ApiError> {
        if let Some(sizes) = &self.inner.sizes
            && let Some((bytes, kind)) = sizes.copy(self, key).await?
        {
            let mut answer = Answer::new(200);
            answer.set_header("content-type", kind);
            answer.body = bytes;
            return Ok(Some(answer));
        }
        Ok(None)
    }

    /// `storage-orphans`: prints each stored key that no row of the
    /// columns given names (the resized copies aside), then how many.
    async fn orphans(&self, cmd: CommandInput) -> Result<(), CommandError> {
        let db = cmd.db()?;
        let columns = orphan_columns(&cmd.args)?;
        let named = named_keys(&db, &columns).await?;
        let mut orphans = 0;
        for key in self.keys(None).await.map_err(|e| e.to_string())? {
            if self.is_copy(&key) {
                continue;
            }
            if !named.contains(&key) {
                println!("{key}");
                orphans += 1;
            }
        }
        eprintln!("{orphans} files no row names");
        Ok(())
    }
}

/// What `storage-init` prints.
fn said(place: &Place) -> String {
    match place {
        Place::BucketMade(name) => format!("made the bucket {name}"),
        Place::Bucket(name) => format!("the bucket {name} is there"),
        Place::Folder(folder) => format!("the folder {} is there", folder.display()),
    }
}

/// The columns `storage-orphans` reads: `--column table.column`, once per
/// column, at least one.
fn orphan_columns(args: &[String]) -> Result<Vec<String>, CommandError> {
    let mut columns = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--column", Some(column)) => columns.push(column.clone()),
            _ => return Err("usage: storage-orphans --column table.column…".into()),
        }
    }
    if columns.is_empty() {
        return Err("name the columns of files: --column table.column".into());
    }
    Ok(columns)
}

/// The keys the `columns` (`table.column`) name, in every row.
async fn named_keys(db: &Db, columns: &[String]) -> Result<HashSet<String>, CommandError> {
    let mut named = HashSet::new();
    for column in columns {
        let (table, column) = column
            .split_once('.')
            .ok_or_else(|| format!("{column}: expected table.column"))?;
        let ok = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok(table) || !ok(column) {
            return Err(format!("{table}.{column}: not a column's name").into());
        }
        let sql = format!(
            "SELECT DISTINCT CAST(\"{column}\" AS text) FROM \"{table}\" WHERE \"{column}\" <> ''"
        );
        let rows: Vec<(String,)> = db.query_sql(&sql, &[]).await.map_err(|e| e.to_string())?;
        named.extend(rows.into_iter().map(|row| row.0));
    }
    Ok(named)
}
