//! [`Assets`]: a folder of the front end's files (a Vite build's
//! `dist/assets`) served at a path, kept a year by browsers (a build names
//! its files by their content's hash), with an `ETag` and `304`; and an
//! SPA's fallback, its `index.html` for a path that is no file. The files
//! are read from the disk, or built into the binary (`embedded.rs`).

#[cfg(feature = "embedded-assets")]
mod embedded;

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use zeste::api::{Answer, Plugin, Request, Route, Setup};

/// Where an [`Assets`]' files are read.
#[derive(Clone)]
enum Source {
    /// A folder on the disk, read at each request.
    Folder(PathBuf),
    /// Files built into the binary ([`Assets::embedded`]): a file by its
    /// path, its bytes and its hash.
    #[cfg(feature = "embedded-assets")]
    Embedded(embedded::Get),
}

/// The files of a folder, served at a path (book: "Pages", "Assets"): a
/// year in browsers' caches, an `ETag`, an SPA's fallback.
#[derive(Clone)]
pub struct Assets {
    /// The path its files are under, without a trailing slash: `/assets`,
    /// or `""` at the site's root.
    path: String,
    /// Where its files are.
    source: Source,
    /// `Cache-Control`'s `max-age`, in seconds; a year by default.
    max_age: u64,
    /// The file answered for a path that is no file (an SPA's
    /// `index.html`).
    spa: Option<String>,
}

impl Assets {
    /// The files of `folder` at `path/…` (`"/assets"`,
    /// `"front/dist/assets"`; `"/"`: at the site's root), kept a year
    /// (`immutable`).
    pub fn folder(path: &str, folder: impl Into<PathBuf>) -> Assets {
        Assets {
            path: mount_path(path),
            source: Source::Folder(folder.into()),
            max_age: 31_536_000,
            spa: None,
        }
    }

    /// Kept `seconds` (files not named by their hash), not `immutable`.
    pub fn cache(mut self, seconds: u64) -> Assets {
        self.max_age = seconds;
        self
    }

    /// `file` (`"index.html"`) for a path under it that is no file: a
    /// front-end router's pages. Sent `no-cache`: it names the build's
    /// files.
    pub fn spa(mut self, file: &str) -> Assets {
        self.spa = Some(file.to_owned());
        self
    }

    /// The answer of `rest` (the path after the prefix).
    async fn served(&self, request: &Request, rest: &str) -> Answer {
        let Some(relative) = safe(rest) else {
            return Answer::new(404);
        };
        let index = self
            .spa
            .as_deref()
            .is_some_and(|spa| relative == Path::new(spa));
        if let Some(answer) = self.read(request, &relative, index).await {
            return answer;
        }
        match &self.spa {
            Some(spa) => self
                .read(request, Path::new(spa), true)
                .await
                .unwrap_or_else(|| Answer::new(404)),
            None => Answer::new(404),
        }
    }

    /// The answer of the file at `relative`, from its source; `None` when
    /// there is none. `fallback`: the SPA's index, sent `no-cache`.
    async fn read(&self, request: &Request, relative: &Path, fallback: bool) -> Option<Answer> {
        match &self.source {
            Source::Folder(folder) => self.file(request, &folder.join(relative), fallback).await,
            #[cfg(feature = "embedded-assets")]
            Source::Embedded(get) => {
                let (bytes, etag) = get(&relative.to_string_lossy())?;
                let mut answer = self.headed(request, &etag, fallback);
                if answer.status != 304 {
                    answer.set_header("content-type", content_type(relative));
                    answer.body = bytes;
                }
                Some(answer)
            }
        }
    }

    /// The headers of a file of tag `etag`: its keeping, a `304` when the
    /// browser has it.
    fn headed(&self, request: &Request, etag: &str, fallback: bool) -> Answer {
        let mut answer = Answer::new(200);
        answer.set_header("etag", etag);
        answer.set_header(
            "cache-control",
            match (fallback, self.max_age) {
                (true, _) => "no-cache".to_owned(),
                (false, 31_536_000) => "public, max-age=31536000, immutable".to_owned(),
                (false, age) => format!("public, max-age={age}"),
            },
        );
        if request
            .header("if-none-match")
            .is_some_and(|tags| tags.split(',').any(|t| t.trim() == etag || t.trim() == "*"))
        {
            answer.status = 304;
        }
        answer
    }

    /// `file`'s answer, from the disk; `None` when it is not a file.
    async fn file(&self, request: &Request, file: &Path, fallback: bool) -> Option<Answer> {
        let meta = tokio::fs::metadata(file)
            .await
            .ok()
            .filter(|m| m.is_file())?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let etag = format!("\"{:x}-{modified:x}\"", meta.len());
        let mut answer = self.headed(request, &etag, fallback);
        if answer.status == 304 {
            return Some(answer);
        }
        let bytes = tokio::fs::read(file).await.ok()?;
        answer.set_header("content-type", content_type(file));
        answer.body = bytes;
        Some(answer)
    }
}

/// The path files are mounted under: one leading `/`, no trailing one,
/// `""` for the site's root (its route is then `/*`, not `//*`).
fn mount_path(path: &str) -> String {
    match path.trim_matches('/') {
        "" => String::new(),
        inner => format!("/{inner}"),
    }
}

/// `rest` as a path inside the folder: `None` when it climbs out (`..`)
/// or is absolute.
fn safe(rest: &str) -> Option<PathBuf> {
    let path = Path::new(rest.trim_start_matches('/'));
    path.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then(|| path.to_path_buf())
}

/// A file's type, by its extension.
fn content_type(file: &Path) -> &'static str {
    let extension = file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "txt" => "text/plain; charset=utf-8",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

impl Plugin for Assets {
    /// `{path}/*`, and with an SPA the bare path too (`/`, `/app`): the
    /// front end's first page.
    fn install(self, setup: &mut Setup<'_>) {
        let assets = Arc::new(self);
        let tail = format!("{}/*", assets.path);
        let bare = match assets.path.as_str() {
            "" => "/".to_owned(),
            path => path.to_owned(),
        };
        let served = assets.clone();
        let files = Route::get(&tail, move |call| {
            let assets = served.clone();
            async move {
                let rest = call.rest.unwrap_or_default();
                assets.served(&call.request, &rest).await
            }
        });
        setup.route(files.without_session());
        if assets.spa.is_some() {
            let first = Route::get(&bare, move |call| {
                let assets = assets.clone();
                async move { assets.served(&call.request, "").await }
            });
            setup.route(first.without_session());
        }
    }
}
