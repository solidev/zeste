//! Where the template is: the folder of the Rust file that names it, as
//! the compiler says it (`Span::local_file`), else its path joined to the
//! crate's root (`Span::file`).

use std::path::{Path, PathBuf};

use syn::{Error, LitStr};

/// The calling Rust file and the crate's root.
pub struct Folder {
    /// The Rust file.
    pub rust: PathBuf,
    /// The crate's root (`CARGO_MANIFEST_DIR`), what errors show paths
    /// from.
    pub root: PathBuf,
}

impl Folder {
    /// The folder of the file the compiler names: as it says it, or
    /// relative to the crate's root or one of its parents (a workspace's).
    pub fn of(local: Option<PathBuf>, named: &str) -> Option<Folder> {
        let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
        let rust = local.or_else(|| {
            root.ancestors()
                .map(|dir| dir.join(named))
                .find(|path| path.is_file())
        })?;
        let rust = std::fs::canonicalize(&rust).unwrap_or(rust);
        Some(Folder { rust, root })
    }

    /// The absolute path of `file`, beside the Rust file; an error when it
    /// is not there.
    pub fn file(&self, file: &LitStr) -> syn::Result<String> {
        let folder = self.rust.parent().unwrap_or(Path::new("."));
        let path = folder.join(file.value());
        if path.is_file() {
            let path = std::fs::canonicalize(&path).unwrap_or(path);
            return Ok(path.display().to_string());
        }
        Err(Error::new(
            file.span(),
            format!(
                "`{}` is not beside {} ({}): a template named here is a file in the same folder",
                file.value(),
                self.shown(&self.rust),
                self.shown(&path)
            ),
        ))
    }

    /// `path` from the crate's root, as an error shows it.
    fn shown(&self, path: &Path) -> String {
        let root = std::fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone());
        path.strip_prefix(&root)
            .unwrap_or(path)
            .display()
            .to_string()
    }
}

/// The only file under the crate's `src/` whose path ends with `file`
/// (`books/list.html` for `list.html` named in `src/books/mod.rs`): what an
/// editor's macro server, which does not say the calling file, is given.
/// `None` when there is none, or more than one.
pub fn found_in_src(file: &str) -> Option<String> {
    if file.contains("..") {
        return None;
    }
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
    let mut found = Vec::new();
    search(&root.join("src"), Path::new(file), &mut found);
    match found.as_slice() {
        [one] => Some(one.display().to_string()),
        _ => None,
    }
}

/// The files under `dir` whose path ends with `file`.
fn search(dir: &Path, file: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            search(&path, file, found);
        } else if path.ends_with(file) {
            found.push(path);
        }
    }
}

/// A template's extension (askama's escaping follows it), `html` by
/// default.
pub fn extension(file: &str) -> String {
    Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("html")
        .to_owned()
}
