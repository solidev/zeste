//! A cell: a text for every language ([`Cell::Common`]), or a text per
//! language ([`Texts`]).

use zeste_query::i18n::Language;

/// The language of a table that has one only: `Table` alone is
/// `Table<OneLanguage>`. Its cells are texts, never a text per language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OneLanguage;

impl Language for OneLanguage {
    const ALL: &'static [Self] = &[OneLanguage];
    const CODES: &'static [&'static str] = &[""];

    fn index(self) -> usize {
        0
    }
}

/// Whether `L` names no language: its cells are texts, nothing else.
pub(crate) fn is_one<L: Language>() -> bool {
    L::CODES == OneLanguage::CODES
}

/// What a cell holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell<L> {
    /// One text, right in every language: a number, a name.
    Common(String),
    /// A text per language. One that is absent is to be translated.
    By(Texts<L>),
}

impl<L: Language> Cell<L> {
    /// The text in `lang`: the common one, or that language's. `None`: to
    /// be translated.
    pub fn text(&self, lang: L) -> Option<&str> {
        match self {
            Cell::Common(text) => Some(text),
            Cell::By(texts) => texts.get(lang),
        }
    }

    /// It holds no text, or empty ones only.
    pub fn is_empty(&self) -> bool {
        match self {
            Cell::Common(text) => text.is_empty(),
            Cell::By(texts) => texts.iter().all(|(_, text)| text.is_empty()),
        }
    }

    /// Each of its texts, to be changed.
    pub(crate) fn texts_mut(&mut self) -> impl Iterator<Item = &mut String> {
        let (common, by) = match self {
            Cell::Common(text) => (Some(text), None),
            Cell::By(texts) => (None, Some(texts.0.iter_mut().map(|(_, text)| text))),
        };
        common.into_iter().chain(by.into_iter().flatten())
    }

    /// Each of its texts.
    pub(crate) fn texts(&self) -> impl Iterator<Item = &str> {
        let (common, by) = match self {
            Cell::Common(text) => (Some(text.as_str()), None),
            Cell::By(texts) => (None, Some(texts.iter().map(|(_, text)| text))),
        };
        common.into_iter().chain(by.into_iter().flatten())
    }
}

impl<L> Default for Cell<L> {
    fn default() -> Cell<L> {
        Cell::Common(String::new())
    }
}

impl<L> From<String> for Cell<L> {
    fn from(text: String) -> Cell<L> {
        Cell::Common(text)
    }
}

impl<L> From<&str> for Cell<L> {
    fn from(text: &str) -> Cell<L> {
        Cell::Common(text.to_owned())
    }
}

impl<L> From<Texts<L>> for Cell<L> {
    fn from(texts: Texts<L>) -> Cell<L> {
        Cell::By(texts)
    }
}

/// A text per language, some absent: `Texts::new().with(Lang::Fr, "Prix")`.
/// An absent one is to be translated; an empty one is wanted so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts<L>(Vec<(L, String)>);

impl<L: Language> Texts<L> {
    /// No text.
    pub fn new() -> Texts<L> {
        Texts(Vec::new())
    }

    /// The same with `text` in `lang`.
    pub fn with(mut self, lang: L, text: impl Into<String>) -> Texts<L> {
        self.set(lang, text);
        self
    }

    /// Writes `text` in `lang`, in the place of the one there.
    pub fn set(&mut self, lang: L, text: impl Into<String>) {
        let index = lang.index();
        // In the languages' order, so that two equal cells are equal.
        match self.0.binary_search_by_key(&index, |(l, _)| l.index()) {
            Ok(at) => self.0[at].1 = text.into(),
            Err(at) => self.0.insert(at, (lang, text.into())),
        }
    }

    /// The text in `lang`; `None` when it is to be translated.
    pub fn get(&self, lang: L) -> Option<&str> {
        let found = self.iter().find(|(one, _)| *one == lang);
        found.map(|(_, text)| text)
    }

    /// The texts there are, in the languages' order.
    pub fn iter(&self) -> impl Iterator<Item = (L, &str)> {
        self.0.iter().map(|(lang, text)| (*lang, text.as_str()))
    }
}

impl<L: Language> Default for Texts<L> {
    fn default() -> Texts<L> {
        Texts::new()
    }
}
