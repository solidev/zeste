//! A crate's catalogues, as a call of `tr!` reads them: the application's
//! languages, the crate's master (the language its texts are written
//! in), a `locale/<code>.po` per other language, and the master's own
//! file (the ids' texts). Each file is parsed once per build of the
//! crate and kept while it does not change.
//!
//! A crate that says its `source_language` is a **library**: built for
//! other workspaces, it cannot know their languages, so its catalogues
//! are the `.po` files it has, matched by code, and a language it does
//! not translate shows its master's text.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use zeste_po::{Catalogue, PluralForms};

use crate::metadata;

/// What a crate's calls read.
pub struct Catalogues {
    /// The application's languages, the master first.
    pub codes: Vec<String>,
    /// The language the crate's texts are written in.
    pub master: String,
    /// `translations = "strict"`: a missing translation does not compile.
    pub strict: bool,
    /// A file per language of `codes` but the master, in their order.
    pub files: Vec<File>,
    /// `locale/<master>.po`: the ids' texts.
    pub master_file: File,
    /// The files a change of which rebuilds the crate.
    pub tracked: Vec<PathBuf>,
    /// Whether it is a library's catalogue (`source_language`): matched
    /// by code, its files the ones it has.
    pub library: bool,
    /// A library's list of its texts, `locale/<crate>.pot`, and the
    /// crate's name (what an application's files are keyed by).
    pub pot: Option<(String, File)>,
}

/// Where a language's arm goes: its place in the application's
/// `languages`, or its code for a library.
#[derive(Clone, PartialEq)]
pub enum Place {
    Index(usize),
    Code(String),
}

/// One language's catalogue.
pub struct File {
    /// Its language.
    pub code: String,
    /// `locale/en.po`: what the errors call it.
    pub name: String,
    /// Its entries; `None` when the file does not exist.
    pub catalogue: Option<Arc<Catalogue>>,
}

impl File {
    /// Its plural rule, from its header: an error when the header does
    /// not say it, or says it wrong.
    pub fn plural_forms(&self) -> Result<PluralForms, String> {
        let missing = format!(
            "{} does not say its `Plural-Forms`, which a plural needs: \
             `\"Plural-Forms: {}\\n\"` in its header",
            self.name,
            zeste_po::default_plural_forms(&self.code)
        );
        let forms = self.catalogue.as_ref().and_then(|c| c.plural_forms());
        match forms {
            Some(Ok(forms)) => Ok(forms),
            Some(Err(why)) => Err(format!("{}: {why}", self.name)),
            None => Err(missing),
        }
    }
}

impl Catalogues {
    /// The catalogues of the crate being built: a library's when it says
    /// its `source_language`, else an application crate's.
    pub fn of_crate() -> Result<Catalogues, String> {
        let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
        let own = dir.join("Cargo.toml");
        let package = std::fs::read_to_string(&own).unwrap_or_default();
        let source =
            metadata::section_value(&package, "[package.metadata.zeste]", "source_language")
                .map(|v| v.trim().trim_matches('"').to_owned());
        match source {
            Some(master) => Catalogues::library(&dir, master, own),
            None => Catalogues::application(&dir, own),
        }
    }

    /// A library's: its master, and each `locale/<code>.po` it has.
    fn library(dir: &Path, master: String, own: PathBuf) -> Result<Catalogues, String> {
        let mut tracked = vec![own];
        let mut codes: Vec<String> = std::fs::read_dir(dir.join("locale"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_suffix(".po")
                    .map(str::to_owned)
            })
            .filter(|code| *code != master)
            .collect();
        codes.sort();
        let mut load = |code: &str| file(dir, code, &mut tracked);
        let files = codes.iter().map(|c| load(c)).collect::<Result<_, _>>()?;
        let master_file = load(&master)?;
        let name = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
        let pot = listed(dir, &name, &mut tracked)?;
        Ok(Catalogues {
            codes,
            master,
            strict: false,
            files,
            master_file,
            tracked,
            library: true,
            pot: Some((name, pot)),
        })
    }

    /// An application crate's: the workspace's languages, a file per
    /// language but the master.
    fn application(dir: &Path, own: PathBuf) -> Result<Catalogues, String> {
        let (codes, manifest) = metadata::languages()?;
        let workspace = std::fs::read_to_string(&manifest).unwrap_or_default();
        let strict = metadata::value(&workspace, "translations")
            .is_some_and(|v| v.trim().trim_matches('"') == "strict");
        let master = codes[0].clone();
        let mut tracked = vec![manifest, own];
        let mut load = |code: &str| file(dir, code, &mut tracked);
        let files = codes
            .iter()
            .filter(|c| **c != master)
            .map(|c| load(c))
            .collect::<Result<_, _>>()?;
        let master_file = load(&master)?;
        Ok(Catalogues {
            codes,
            master,
            strict,
            files,
            master_file,
            tracked,
            library: false,
            pot: None,
        })
    }

    /// Each language's catalogue and where its arm goes: by place in the
    /// application's `languages`, or by code in a library.
    pub fn places(&self) -> Vec<(Place, &File)> {
        if self.library {
            return self
                .files
                .iter()
                .map(|f| (Place::Code(f.code.clone()), f))
                .collect();
        }
        let file = |code: &String| self.files.iter().find(|f| &f.code == code);
        self.codes
            .iter()
            .enumerate()
            .filter_map(|(at, code)| Some((Place::Index(at), file(code)?)))
            .collect()
    }

    /// The master's plural rule: its file's, else zeste's table's, when it
    /// has two forms (a text of the code has two); `n != 1` otherwise.
    pub fn master_forms(&self) -> PluralForms {
        let english = || PluralForms::parse("nplurals=2; plural=(n != 1);").expect("a rule");
        let table = PluralForms::parse(zeste_po::default_plural_forms(&self.master)).ok();
        let forms = self.master_file.plural_forms().ok().or(table);
        forms.filter(|f| f.count == 2).unwrap_or_else(english)
    }
}

/// `locale/<code>.po` of the crate in `dir`, read (or taken from what an
/// earlier call read).
fn file(dir: &Path, code: &str, tracked: &mut Vec<PathBuf>) -> Result<File, String> {
    at(dir, code, format!("locale/{code}.po"), tracked)
}

/// A library's `locale/<crate>.pot`: the list of its texts.
pub fn listed(dir: &Path, crate_name: &str, tracked: &mut Vec<PathBuf>) -> Result<File, String> {
    at(dir, crate_name, format!("locale/{crate_name}.pot"), tracked)
}

/// The catalogue at `name` (from `dir`), as a language's file.
pub fn at(
    dir: &Path,
    code: &str,
    name: String,
    tracked: &mut Vec<PathBuf>,
) -> Result<File, String> {
    let path = dir.join(&name);
    let catalogue = match std::fs::metadata(&path) {
        Ok(meta) => {
            tracked.push(path.clone());
            Some(cached(&path, &meta, &name)?)
        }
        Err(_) => None,
    };
    Ok(File {
        code: code.to_owned(),
        name,
        catalogue,
    })
}

/// What the files parsed in this process hold, by path: kept while the
/// file's time and length do not change (an editor's macro server lives
/// longer than a build).
type Cache = BTreeMap<PathBuf, (Option<SystemTime>, u64, Arc<Catalogue>)>;

static CACHE: Mutex<Cache> = Mutex::new(BTreeMap::new());

/// The catalogue at `path`, parsed once while it does not change.
fn cached(path: &Path, meta: &std::fs::Metadata, name: &str) -> Result<Arc<Catalogue>, String> {
    let stamp = (meta.modified().ok(), meta.len());
    let mut cache = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((time, len, catalogue)) = cache.get(path)
        && (*time, *len) == stamp
    {
        return Ok(catalogue.clone());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
    let catalogue = Arc::new(Catalogue::parse(&text).map_err(|e| format!("{name}, {e}"))?);
    cache.insert(path.to_owned(), (stamp.0, stamp.1, catalogue.clone()));
    Ok(catalogue)
}
