//! [`SiteLanguage`]: what a site needs of its languages: their list,
//! their codes, the master. A site in one language uses
//! [`OneLanguage`] (the default of [`Pages`](super::Pages)); with the
//! feature `i18n`, every [`zeste::i18n::Language`](zeste::i18n::Language)
//! is one, and a page's `ctx` reads in its language.

use std::fmt;

use zeste::api::Ctx;

/// A site's languages: each has a place (`0`, the master, at the root),
/// a code (its URLs' prefix, `en`), and sets a page's context.
pub trait SiteLanguage: Copy + Eq + fmt::Debug + Send + Sync + 'static {
    /// Every language, the master first.
    const ALL: &'static [Self];

    /// Its place in the list: `0` for the master.
    fn index(self) -> usize;

    /// Its code (`en`): the prefix of its pages, `hreflang`.
    fn code(self) -> &'static str;

    /// The master: the first of the list, at the root.
    fn master() -> Self {
        Self::ALL[0]
    }

    /// The context of a page in this language: with `i18n`, the language
    /// then the master (`ctx.langs()`); a site in one language leaves it.
    fn context(self, ctx: Ctx) -> Ctx {
        ctx
    }
}

/// The language of a site that has one: no prefix, no `i18n`. The
/// default of [`Pages`](super::Pages), [`Page`](super::Page) and
/// [`PageCall`](super::PageCall): `PageCall` is `PageCall<OneLanguage>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OneLanguage;

impl SiteLanguage for OneLanguage {
    const ALL: &'static [OneLanguage] = &[OneLanguage];

    fn index(self) -> usize {
        0
    }

    /// No code: the template says its own (`<html lang="fr">`).
    fn code(self) -> &'static str {
        ""
    }
}

#[cfg(feature = "i18n")]
impl<L: zeste::i18n::Language> SiteLanguage for L {
    const ALL: &'static [L] = L::ALL;

    fn index(self) -> usize {
        zeste::i18n::Language::index(self)
    }

    fn code(self) -> &'static str {
        zeste::i18n::Language::code(self)
    }

    fn master() -> L {
        <L as zeste::i18n::Language>::master()
    }

    fn context(self, ctx: Ctx) -> Ctx {
        ctx.with_langs(zeste::i18n::Langs::from(self))
    }
}
