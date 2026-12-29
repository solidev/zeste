//! Translated fields (`#[i18n]`): the application's languages, chosen
//! when the code compiles (`[workspace.metadata.zeste] languages`), and a
//! request's preferred ones.
//!
//! - [`Language`]: what `#[derive(zeste::Languages)]` implements on the
//!   application's enum (`enum Lang { Fr, En }`), its variants the list's,
//!   in its order, the first the master;
//! - [`Langs`]: languages in the order they are preferred, the master
//!   always last: what a translated field is read along;
//! - [`HasLanguage`]: what says a language, for translations (`tr!`).

use std::fmt;

mod status;

pub use crate::translate::{HasLanguage, tr};
pub use status::{Accept, Status, accept, accepted_text, set_accept, stale};

/// The application's languages: an enum whose variants are the codes of
/// `[workspace.metadata.zeste] languages`, in that order
/// (`#[derive(zeste::Languages)]` writes it, and checks it).
pub trait Language: Copy + Eq + fmt::Debug + Send + Sync + 'static {
    /// Every language, the master first.
    const ALL: &'static [Self];
    /// Their codes (`fr`, `en`, `pt_br`), in the same order.
    const CODES: &'static [&'static str];

    /// Its place in the list: `0` for the master. A translated field's
    /// columns are in this order.
    fn index(self) -> usize;

    /// Its code: `fr`.
    fn code(self) -> &'static str {
        Self::CODES[self.index()]
    }

    /// The master language: the first of the list, whose columns are
    /// never null.
    fn master() -> Self {
        Self::ALL[0]
    }

    /// The language of a code (`"en"`); `None` for a code not in the list.
    fn parse(code: &str) -> Option<Self> {
        let at = Self::CODES.iter().position(|c| *c == code)?;
        Some(Self::ALL[at])
    }
}

/// Languages in the order they are preferred (`[Es, En, Fr]`), each once,
/// the master always last: a translated field is read in the first of
/// them that has a text. One language converts into it, followed by the
/// master (`Lang::En` is `[En, Fr]`).
#[derive(Clone, PartialEq, Eq)]
pub struct Langs<L> {
    order: Vec<L>,
}

impl<L: Language> Langs<L> {
    /// `langs` in this order, repeats left out, the master added last
    /// when it is not there (and moved last when it is).
    pub fn new(langs: impl IntoIterator<Item = L>) -> Langs<L> {
        let master = L::master();
        let mut order: Vec<L> = Vec::new();
        for lang in langs {
            if lang != master && !order.contains(&lang) {
                order.push(lang);
            }
        }
        order.push(master);
        Langs { order }
    }

    /// The master alone: what a request reads before it has a language.
    pub fn master() -> Langs<L> {
        Langs {
            order: vec![L::master()],
        }
    }

    /// The languages, the preferred first, the master last.
    pub fn iter(&self) -> impl Iterator<Item = L> + '_ {
        self.order.iter().copied()
    }

    /// The preferred language: the first.
    pub fn first(&self) -> L {
        self.order[0]
    }

    /// Their places in the list ([`Language::index`]), in order: what a
    /// translated field's columns are read by.
    pub fn indexes(&self) -> impl Iterator<Item = usize> + '_ {
        self.order.iter().map(|lang| lang.index())
    }
}

impl<L: Language> Default for Langs<L> {
    fn default() -> Langs<L> {
        Langs::master()
    }
}

impl<L: Language> From<L> for Langs<L> {
    fn from(lang: L) -> Langs<L> {
        Langs::new([lang])
    }
}

impl<L: Language> From<&Langs<L>> for Langs<L> {
    fn from(langs: &Langs<L>) -> Langs<L> {
        langs.clone()
    }
}

impl<L: Language, const N: usize> From<[L; N]> for Langs<L> {
    fn from(langs: [L; N]) -> Langs<L> {
        Langs::new(langs)
    }
}

impl<L: Language> fmt::Debug for Langs<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let codes: Vec<&str> = self.iter().map(Language::code).collect();
        write!(f, "Langs{codes:?}")
    }
}

/// A translated field in the first of several languages' columns that
/// has a text: `COALESCE(title_es, title_en, title_fr)`, the columns given
/// in the order of the preferred languages (the master's last). What
/// `Article::i18n().title(langs)` writes.
pub fn first_text<N: crate::path::Nullity>(
    columns: Vec<crate::expr::Expr>,
) -> crate::path::Typed<String, N> {
    let mut columns = columns;
    match columns.len() {
        1 => crate::path::Typed::new(columns.remove(0)),
        _ => crate::path::Typed::new(crate::expr::Expr::Func("COALESCE", columns)),
    }
}

#[cfg(test)]
mod tests;
