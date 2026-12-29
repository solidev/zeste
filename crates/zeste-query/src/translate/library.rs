//! A library's texts translated by the application (Django's
//! `LOCALE_PATHS`; book: "Translations", "Translating a library"): what
//! a library lists ([`Catalogue`], from its `locale/<crate>.pot`), what
//! the application's files give ([`Libraries`], from its
//! `locale/<library>/<code>.po`, read when it compiles), and the table a
//! library's call reads first ([`install`], [`replaced`]).

use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::sync::OnceLock;

/// A library's texts, as its `locale/<crate>.pot` lists them: what an
/// application checks its translations against (`zeste check`) and
/// starts its files from (`zeste messages --library`).
#[derive(Debug)]
pub struct Catalogue {
    /// The library's crate (`zeste-api`).
    pub name: &'static str,
    /// The language its texts are written in.
    pub master: &'static str,
    /// The languages it translates itself (its `locale/<code>.po`).
    pub languages: &'static [&'static str],
    /// Its texts.
    pub texts: &'static [Listed],
}

/// One text of a library.
#[derive(Debug)]
pub struct Listed {
    /// Its `msgctxt`.
    pub context: Option<&'static str>,
    /// Its `msgid`, the library's master text.
    pub id: &'static str,
    /// Its `msgid_plural`, for a plural.
    pub plural: Option<&'static str>,
    /// The values it names.
    pub values: &'static [&'static str],
}

/// An application's translations of its libraries: what
/// `zeste::translate::libraries!()` reads from its `locale/<library>/`.
/// Each application has its own (`Application::translations`), which a
/// library's call reaches through what says its language
/// ([`HasLanguage::translations`](super::HasLanguage::translations)).
#[derive(Debug)]
pub struct Libraries {
    /// Each translation.
    pub entries: &'static [Entry],
    /// The entries by key, made at the first look up.
    index: OnceLock<Table>,
}

impl Libraries {
    /// The translations `entries`.
    pub const fn new(entries: &'static [Entry]) -> Libraries {
        Libraries {
            entries,
            index: OnceLock::new(),
        }
    }

    /// The translation of the text `key` in the language `code`.
    pub fn get(&self, key: u64, code: &str) -> Option<&Text> {
        let index = self.index.get_or_init(|| {
            let mut table: Table = HashMap::new();
            for (at, entry) in self.entries.iter().enumerate() {
                table.entry(entry.key).or_default().push(at);
            }
            table
        });
        let at = index
            .get(&key)?
            .iter()
            .find(|at| self.entries[**at].code == code)?;
        Some(&self.entries[*at].text)
    }
}

/// One text of a library in one language, as the application translates
/// it.
#[derive(Debug)]
pub struct Entry {
    /// The library (`zeste-api`: its folder's name).
    pub library: &'static str,
    /// The language.
    pub code: &'static str,
    /// The text's `msgctxt`.
    pub context: Option<&'static str>,
    /// Its `msgid`.
    pub id: &'static str,
    /// Its `msgid_plural`.
    pub plural: Option<&'static str>,
    /// The key the library's call looks it up by.
    pub key: u64,
    /// The translation.
    pub text: Text,
}

/// A translation, its values in their places.
#[derive(Debug)]
pub enum Text {
    /// One text.
    Single(&'static [Part]),
    /// A plural: the form of a count, and each form.
    Forms(fn(u64) -> usize, &'static [&'static [Part]]),
}

/// A piece of a translation.
#[derive(Debug)]
pub enum Part {
    /// Text as it is.
    Lit(&'static str),
    /// A value, by its name (`{name}`).
    Value(&'static str),
}

/// The entries' places, by key.
type Table = HashMap<u64, Vec<usize>>;

/// The process's default translations: the first application's, for a
/// library's call whose language says no application (a bare languages'
/// enum, in a job).
static DEFAULT: OnceLock<&'static Libraries> = OnceLock::new();

/// Makes `libraries` the process's default translations, when no
/// application gave its own before (the first application's).
pub fn install(libraries: &'static Libraries) {
    let _ = DEFAULT.set(libraries);
}

/// The translation of a library's text `key` in the language `code`:
/// from `libraries` (the application the language comes with), else
/// from the process's default.
pub fn replaced(
    libraries: Option<&'static Libraries>,
    key: u64,
    code: &str,
) -> Option<&'static Text> {
    if code.is_empty() {
        return None;
    }
    libraries.or_else(|| DEFAULT.get().copied())?.get(key, code)
}

impl Text {
    /// The text, when it is one without values: what a call that gives a
    /// `&'static str` answers.
    pub fn literal(&self) -> Option<&'static str> {
        match self {
            Text::Single([]) => Some(""),
            Text::Single([Part::Lit(text)]) => Some(text),
            _ => None,
        }
    }

    /// The text written with `values` (a plural's form by `count`).
    pub fn render(&self, values: &[(&str, &dyn Display)], count: u64) -> String {
        let parts = match self {
            Text::Single(parts) => *parts,
            Text::Forms(rule, forms) => forms
                .get(rule(count))
                .or(forms.last())
                .copied()
                .unwrap_or(&[]),
        };
        let mut out = String::new();
        for part in parts {
            match part {
                Part::Lit(text) => out.push_str(text),
                Part::Value(name) => {
                    if let Some((_, value)) = values.iter().find(|(n, _)| n == name) {
                        let _ = write!(out, "{value}");
                    }
                }
            }
        }
        out
    }
}

/// What a library's generated test checks (`catalogue!`): its list of
/// texts at `path` is `expected`, what its code holds. `ZESTE_BLESS=1`
/// writes it instead.
#[allow(clippy::panic)]
pub fn check_list(expected: &str, path: &str, crate_name: &str) {
    let actual = std::fs::read_to_string(path).unwrap_or_default();
    if actual == expected {
        return;
    }
    if std::env::var_os("ZESTE_BLESS").is_some() {
        if let Err(error) = std::fs::write(path, expected) {
            panic!("{path}: {error}");
        }
        return;
    }
    panic!(
        "{path} is not the list of the texts {crate_name}'s code has (a text lost, or one added \
         without it): run `zeste messages -p {crate_name}`"
    );
}

#[cfg(test)]
mod tests {
    #[test]
    #[should_panic(expected = "is not the list of the texts lib's code has")]
    fn a_stale_list_fails_the_library_s_test() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("stale-list.pot");
        std::fs::write(&path, "msgid \"Lost\"\nmsgstr \"\"\n").unwrap();
        super::check_list(
            "msgid \"Kept\"\nmsgstr \"\"\n",
            &path.display().to_string(),
            "lib",
        );
    }
}
