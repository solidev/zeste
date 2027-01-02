//! Files on a local disk or in S3 (features `storage`, `storage-s3`).
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#storage
//! let storage = Storage::from_env().expect("ZESTE_STORAGE");
//!
//! # // from: examples/services/src/lib.rs#with-storage
//! // The scans and the photos, resized copies on request.
//! .with(storage.sizes(zeste::images::Sizes::new()))
//! ```
//!
//! The plugin gives the application its
//! [`Files`](zeste::api::files::Files): what the pipeline stores the files
//! of a request with ([`Upload`](zeste::api::files::Upload)), and what an
//! answer's [`File`](zeste::db::types::File) columns are told with (`{url,
//! name, size}`).
//!
//! Through `object_store`: a local folder ([`Storage::local`]), S3 or what
//! speaks it ([`Storage::s3`], with `storage-s3`). From the environment
//! ([`Storage::from_env`]):
//!
//! | | |
//! | --- | --- |
//! | `ZESTE_STORAGE` | `file:///srv/media`, or `s3://bucket/prefix` (the `AWS_*` variables: `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_REGION`, `AWS_ENDPOINT`, `AWS_ALLOW_HTTP`); `./media` when unset |
//! | `ZESTE_MEDIA_URL` | the public address of the files (`https://files.example.org/media/`); without it, a local folder is served by the application at `/media/…`, and an S3 bucket answers with signed addresses that expire |
//!
//! A file's size is asked of the storage once (a key's content never
//! changes: its name is its content's hash), then remembered.
//!
//! This file holds [`Storage`], where it stores and its settings; the rest:
//!
//! - `objects.rs`: the files by key (stored, read, deleted, listed) and a
//!   download;
//! - `sending.rs`, `ranges.rs`: a file sent as it is read, a range of it,
//!   a `304` (`ETag`, `Last-Modified`);
//! - `srcset.rs`: an image with its resized copies, for a page's `<img>`;
//! - `plugin.rs`: the application's `Files`, the served path, the
//!   `storage-orphans` command;
//! - `place.rs`, `bucket.rs`: the bucket made (`storage-init`), the
//!   warning of a storage nobody chose.

// What the derives write, `::zeste::…`, is zeste's core: this crate is a
// plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use object_store::ObjectStore;

pub use copies::{Copied, Copies};
pub use place::Place;
pub use srcset::{Attributes, Srcset};

#[cfg(feature = "s3")]
mod bucket;
mod copies;
mod objects;
mod place;
mod plugin;
mod ranges;
mod sending;
mod signed;
mod srcset;
mod streams;

/// The storage plugin: see the [module](self).
#[derive(Clone)]
pub struct Storage {
    inner: Arc<Inner>,
}

struct Inner {
    store: Arc<dyn ObjectStore>,
    /// The bucket that signs addresses, and the prefix of the keys in it.
    #[cfg(feature = "s3")]
    signer: Option<(Arc<object_store::aws::AmazonS3>, String)>,
    /// The bucket itself, for `storage-init`.
    #[cfg(feature = "s3")]
    bucket: Option<bucket::Bucket>,
    /// The folder of a local storage, from the root of the disk.
    folder: Option<std::path::PathBuf>,
    /// The default folder was taken: `ZESTE_STORAGE` is not set.
    unchosen: Option<place::Unchosen>,
    /// The public address the keys are below.
    base_url: Option<String>,
    /// Served by the application, below this path.
    serve: Option<String>,
    /// Folders whose files are never served nor given an address: only
    /// [`Storage::download`] answers them.
    private: Vec<String>,
    /// A download is handed to the web server (nginx's `X-Accel-Redirect`)
    /// at this internal path, then the key.
    accel: Option<String>,
    expiry: Duration,
    /// The key signed links are signed with (`signed.rs`).
    signing: Option<Vec<u8>>,
    /// Where they are served.
    signed_path: String,
    known: Mutex<HashMap<String, Known>>,
    /// Copies of the files answered on the served path (the images'
    /// resized copies, `zeste::images::Sizes`).
    sizes: Option<Arc<dyn Copies>>,
}

#[derive(Clone, Default)]
struct Known {
    size: Option<u64>,
    signed: Option<(String, Instant)>,
}

const REMEMBERED: usize = 100_000;

impl Storage {
    fn of(store: Arc<dyn ObjectStore>) -> Storage {
        Storage {
            inner: Arc::new(Inner {
                store,
                #[cfg(feature = "s3")]
                signer: None,
                #[cfg(feature = "s3")]
                bucket: None,
                folder: None,
                unchosen: None,
                base_url: None,
                serve: None,
                private: Vec::new(),
                accel: None,
                expiry: Duration::from_secs(3600),
                signing: None,
                signed_path: signed::SIGNED_PATH.to_owned(),
                known: Mutex::new(HashMap::new()),
                sizes: None,
            }),
        }
    }

    #[allow(
        clippy::expect_used,
        reason = "a mistake of the application's start, said in words at the first run of anything"
    )]
    fn change(mut self, f: impl FnOnce(&mut Inner)) -> Storage {
        f(Arc::get_mut(&mut self.inner).expect("a Storage was cloned or installed before this setting: call the builder methods first, then clone it or give it to the application"));
        self
    }

    /// Files in the folder `root`, created if it is not there.
    pub fn local(root: impl AsRef<std::path::Path>) -> Result<Storage, String> {
        let root = root.as_ref();
        std::fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
        let store = object_store::local::LocalFileSystem::new_with_prefix(root)
            .map_err(|e| e.to_string())?;
        let folder = root.canonicalize().unwrap_or_else(|_| root.to_owned());
        Ok(Storage::of(Arc::new(store)).change(|inner| inner.folder = Some(folder)))
    }

    /// Files in the S3 bucket `bucket`, below `prefix`, with the
    /// credentials and the endpoint of the `AWS_*` variables. Without
    /// [`Storage::base_url`], an answer gives signed addresses.
    #[cfg(feature = "s3")]
    #[allow(
        clippy::expect_used,
        reason = "an `Arc` made two lines above has one owner"
    )]
    pub fn s3(bucket: &str, prefix: &str) -> Result<Storage, String> {
        let builder = object_store::aws::AmazonS3Builder::from_env().with_bucket_name(bucket);
        let region = builder.get_config_value(&object_store::aws::AmazonS3ConfigKey::Region);
        let s3 = builder.build().map_err(|e| e.to_string())?;
        let s3 = Arc::new(s3);
        let prefix = prefix.trim_matches('/');
        let store: Arc<dyn ObjectStore> = match prefix.is_empty() {
            true => s3.clone(),
            false => Arc::new(object_store::prefix::PrefixStore::new(s3.clone(), prefix)),
        };
        let mut storage = Storage::of(store);
        let inner = Arc::get_mut(&mut storage.inner).expect("new");
        inner.bucket = Some(bucket::Bucket {
            name: bucket.to_owned(),
            region,
            s3: s3.clone(),
        });
        inner.signer = Some((s3, prefix.to_owned()));
        Ok(storage)
    }

    /// From `ZESTE_STORAGE` and `ZESTE_MEDIA_URL`: see the [module](self).
    /// Without `ZESTE_STORAGE`, the folder `./media`, wherever the program
    /// was started: its first write says which, as a warning.
    pub fn from_env() -> Result<Storage, String> {
        // A variable set to nothing is one not set (`zeste::db::settings`).
        let var = zeste::db::settings::text;
        let chosen = var("ZESTE_STORAGE");
        let unchosen = chosen.is_none();
        let location = chosen.unwrap_or_else(|| "file://./media".to_owned());
        let media_url = var("ZESTE_MEDIA_URL");
        let storage = if let Some(path) = location.strip_prefix("file://") {
            let storage = Storage::local(path)?;
            match media_url {
                Some(_) => storage,
                None => storage.serve("/media"),
            }
        } else if let Some(rest) = location.strip_prefix("s3://") {
            #[cfg(feature = "s3")]
            {
                let (bucket, prefix) = rest.split_once('/').unwrap_or((rest, ""));
                Storage::s3(bucket, prefix)?
            }
            #[cfg(not(feature = "s3"))]
            {
                let _ = rest;
                return Err("ZESTE_STORAGE=s3://…: zeste is built without storage-s3".to_owned());
            }
        } else {
            return Err(format!(
                "ZESTE_STORAGE={location}: expected file:///folder or s3://bucket/prefix"
            ));
        };
        let storage = match unchosen {
            true => storage.unchosen(),
            false => storage,
        };
        let storage = match &media_url {
            Some(url) => storage.base_url(url),
            None => storage,
        };
        let storage = match var("ZESTE_STORAGE_PRIVATE") {
            Some(folders) => folders
                .split(',')
                .map(str::trim)
                .filter(|f| !f.is_empty())
                .fold(storage, |storage, folder| storage.private(folder)),
            None => storage,
        };
        let storage = match var("ZESTE_STORAGE_SIGNING_KEY") {
            Some(secret) => storage.signing_key(&secret),
            None => storage,
        };
        Ok(match var("ZESTE_STORAGE_ACCEL") {
            Some(path) => storage.accel_redirect(&path),
            None => storage,
        })
    }

    /// Makes the files of `folder` private: `/media` does not serve them
    /// (404), and an answer gives them no address (`"url": null`); a
    /// route that has checked who asks answers them with
    /// [`Storage::download`]. Also `ZESTE_STORAGE_PRIVATE=exports,documents`.
    pub fn private(self, folder: &str) -> Storage {
        let folder = folder.trim_matches('/').to_owned();
        self.change(|inner| inner.private.push(folder))
    }

    /// Is `key` in a private folder?
    pub fn is_private(&self, key: &str) -> bool {
        self.inner.private.iter().any(|folder| {
            key.strip_prefix(folder.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
    }

    /// Hands the downloads ([`Storage::download`]) to the web server: the
    /// answer is an `X-Accel-Redirect` to `path` then the key, and nginx
    /// sends the file from an `internal` location there (`location
    /// /protected/ { internal; alias /srv/media/; }`). Also
    /// `ZESTE_STORAGE_ACCEL`.
    pub fn accel_redirect(self, path: &str) -> Storage {
        let path = format!("/{}/", path.trim_matches('/'));
        self.change(|inner| inner.accel = Some(path))
    }

    /// The public address the keys are below: a file's URL is this, then
    /// its key.
    pub fn base_url(self, url: &str) -> Storage {
        let url = match url.ends_with('/') {
            true => url.to_owned(),
            false => format!("{url}/"),
        };
        self.change(|inner| inner.base_url = Some(url))
    }

    /// Serves the files at `path/<key>` (`/media`), and gives them that
    /// address when no [`Storage::base_url`] is set: for development, and
    /// for a local folder no web server serves.
    pub fn serve(self, path: &str) -> Storage {
        let path = format!("/{}", path.trim_matches('/'));
        self.change(|inner| inner.serve = Some(path))
    }

    /// Answers copies of the files on the served path ([`Storage::serve`]):
    /// the images' resized copies, `/media/<folder>/<name>--cover_256.webp`
    /// (`zeste::images::Sizes`), or another plugin's [`Copies`].
    pub fn sizes(self, sizes: impl Copies) -> Storage {
        let sizes: Arc<dyn Copies> = Arc::new(sizes);
        self.change(|inner| inner.sizes = Some(sizes))
    }

    /// How long a signed address is valid (an hour by default).
    pub fn expiry(self, expiry: Duration) -> Storage {
        self.change(|inner| inner.expiry = expiry)
    }
}
