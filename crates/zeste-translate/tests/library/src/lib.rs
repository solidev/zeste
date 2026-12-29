//! A library that translates: written in English (`source_language =
//! "en"`), French in its `locale/fr.po`. An application using it may
//! have languages it does not know: its catalogue is matched by code, and
//! a language it does not translate shows its English.

use zeste::translate::{HasLanguage, Translate, tr};

zeste::translate::catalogue!(
    /// The library's list of its texts, and the test that it is its code's.
    pub static CATALOGUE
);

/// A greeting.
pub fn greeting(lang: impl HasLanguage, name: &str) -> String {
    tr!(lang, "Hello {name}", name = name)
}

/// How many on the shelf, right-aligned on three characters.
pub fn aligned(lang: impl HasLanguage, n: u32) -> String {
    tr!(lang, "{n:>3} on the shelf", n = n)
}

/// A word.
pub fn shelf(lang: impl HasLanguage) -> &'static str {
    tr!(lang, "Shelf")
}

/// The library's messages.
#[derive(Translate)]
pub enum Notice {
    /// What is left.
    #[msg("{n} book left", plural = "{n} books left")]
    Left { n: u32 },
}
