//! What zeste's translations stand on (`tr!`, `#[derive(Translate)]`, a
//! choice's `label_in`; book: "Translations"), whatever the features:
//! zeste's own messages are translated by a crate (`zeste-api`) that every
//! application has, with languages or without.
//!
//! - [`HasLanguage`]: what says a language (its place in the
//!   application's `languages`, its code);
//! - [`Translate`]: a message with a text in each language (what the
//!   derive implements), and [`Translatable`], the same behind a pointer;
//! - [`library`]: a library's texts translated by the application;
//! - `tr`: what the macros' code calls.

use std::borrow::Cow;

mod has;
pub mod library;
#[doc(hidden)]
pub mod tr;

pub use has::HasLanguage;

/// A message that has a text in each language: what
/// `#[derive(Translate)]` implements, on an enum of messages or a struct.
pub trait Translate {
    /// The message in the language `lang` says: borrowed when its text has
    /// no value.
    fn text(&self, lang: impl HasLanguage) -> Cow<'static, str>;
}

/// A [`Translate`] message behind a pointer (an error that holds an
/// application's message: `zeste::api::Message::Translated`).
pub trait Translatable: Send + Sync {
    /// The message in the language `lang` says.
    fn text_in(&self, lang: &dyn HasLanguage) -> Cow<'static, str>;
}

impl<T: Translate + Send + Sync> Translatable for T {
    fn text_in(&self, lang: &dyn HasLanguage) -> Cow<'static, str> {
        self.text(lang)
    }
}
