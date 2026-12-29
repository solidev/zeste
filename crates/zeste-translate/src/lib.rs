//! zeste's translations (zeste's feature `translate`, re-exported as
//! `zeste::translate`; book: "Translations").
//!
//! A crate keeps its translations in `locale/<code>.po`, beside its
//! `Cargo.toml`: a gettext catalogue per language of
//! `[workspace.metadata.zeste] languages` but the master, the master's
//! text as each `msgid`. [`tr!`] reads them **when the crate compiles**
//! and writes each call as a `match` on the language over texts written
//! into the binary: nothing is read when the program runs, nothing can
//! be missing.
//!
//! ```
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! use zeste::translate::tr;
//!
//! // crates/zeste-translate/locale/en.po: msgid "Ingrédients", msgstr "Ingredients"
//! assert_eq!(tr!(Lang::En, "Ingrédients"), "Ingredients");
//! assert_eq!(tr!(Lang::Fr, "Ingrédients"), "Ingrédients"); // the master's text
//! let name = "Ada";
//! assert_eq!(tr!(Lang::En, "Bonjour {name}", name = name), "Hello Ada");
//! assert_eq!(tr!(Lang::En, "{n} pain restant", "{n} pains restants", n = 3), "3 breads left");
//! assert_eq!(tr!(Lang::En, ctx = "mois", "Mai"), "May");
//! ```
//!
//! # The forms of `tr!`
//!
//! - `tr!(lang, "text")`: a `&'static str`;
//! - `tr!(lang, "Hello {name}", name = expr)`: a `String`, each value
//!   named as the texts name it (Rust's `{name}`, `{name:>5}`), so that a
//!   translation may put them in its own order;
//! - `tr!(lang, "{n} book", "{n} books", n = count)`: a plural, counted
//!   by the value named `n` (or `count`), any integer; each language
//!   chooses its form by its file's `Plural-Forms`;
//! - `tr!(lang, ctx = "month", "May")`: a context (`msgctxt`), for two
//!   equal texts that translate apart;
//! - `tr!(lang, id = "home.intro")`: a long text, kept out of the code:
//!   its text is in every catalogue, the master's included
//!   (`locale/<master>.po` holds the ids, and only them); a counted id
//!   (`tr!(lang, id = "loans.late", n = count)`) has a plural's forms in
//!   each catalogue.
//!
//! # Messages as types
//!
//! An application's messages (an API's errors, a mail's subjects, a
//! site's words) can be an enum, a variant each, its fields the values:
//!
//! ```
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! use zeste::translate::Translate;
//!
//! #[derive(Translate)]
//! enum Stock {
//!     /// What a translator reads, as `#.` in the catalogues.
//!     #[msg("Ingrédients")]
//!     Title,
//!     #[msg("{n} pain restant", plural = "{n} pains restants")]
//!     Left { n: u32 },
//!     #[msg(id = "accueil.bienvenue")]
//!     Welcome { name: String },
//! }
//!
//! assert_eq!(Stock::Title.text(Lang::En), "Ingredients");
//! assert_eq!(Stock::Left { n: 2 }.text(Lang::Es), "2 panes restantes");
//! assert_eq!(Stock::Welcome { name: "Ada".into() }.text(Lang::En), "Welcome, Ada!");
//! ```
//!
//! `#[msg("..")]` takes `plural = "…"`, `count = field` (else the field
//! `n` or `count`), `ctx = "…"`, or `id = "a.b"` in place of the text; a
//! struct derives it with one `#[msg]` above it. The checks are `tr!`'s,
//! but a field no text names is data, not a mistake.
//!
//! `lang` is anything that says a language ([`HasLanguage`]): the
//! application's `#[derive(Languages)]` enum, a page's call
//! (`&PageCall`), an API request's `&Ctx` (its first language), or a
//! struct that derives `HasLanguage` (a template's: `tr!(self, ..)`).
//!
//! # What is checked when the crate compiles
//!
//! - a value named by the text or by a translation and not given, a
//!   value given and named by no text;
//! - a plural without its count, a translation without as many forms as
//!   its file's `Plural-Forms` says, an entry that is a plural for a text
//!   that is not (or the reverse);
//! - an id that is not a dotted name (`home.intro`), an id missing from
//!   the master's catalogue or empty there;
//! - a `.po` that does not parse (its file and line);
//! - a translation missing or `fuzzy`: the master's text is shown, and
//!   `zeste check` lists it; under `[workspace.metadata.zeste] translations
//!   = "strict"`, it does not compile.
//!
//! # `zeste messages`
//!
//! `zeste messages` (Django's `makemessages`) reads each crate that has a
//! `locale/` folder (or `-p CRATE`, to start one) for `tr!(..)` and
//! `#[msg(..)]`, in every target's sources (the library, binaries, tests,
//! examples, benches, `build.rs`) and its templates, and brings each
//! `locale/<code>.po` up to them: a new text with an empty `msgstr`, its
//! places as `#:`, a `// Translators:` comment above the call (or a
//! message's doc comment) as `#.`, the translations kept, a text the code
//! lost marked `#~`. `zeste check` lists, per crate and language, the
//! texts not translated yet.
//!
//! A crate written in another language than the application's master (a
//! plugin written in English used by a French site) says it:
//! `[package.metadata.zeste] source_language = "en"` in its `Cargo.toml`.

#![warn(missing_docs)]

extern crate zeste_core as zeste;

/// What says a language, for [`tr!`]: the trait, and its derive for a
/// struct that holds one (the field marked `#[language]`, else `lang`,
/// else `page`).
pub use zeste_core::query::translate::HasLanguage;
pub use zeste_macros::HasLanguage;

/// A text in the language `lang` says, from the crate's catalogues: see
/// [the crate's documentation](crate) for its forms and what is checked.
pub use zeste_macros::tr;

/// The derive of [`Translate`]: `#[msg("..")]` on each variant (or on the
/// struct).
pub use zeste_macros::Translate;

/// A message that has a text in each language: what
/// `#[derive(Translate)]` implements (and [`Translatable`], the same
/// behind a pointer).
pub use zeste_core::query::translate::{Translatable, Translate};

/// A library's list of its texts and an application's translations of
/// its libraries: what [`catalogue!`] and [`libraries!`] give.
pub use zeste_core::query::translate::library::{Catalogue, Libraries};

/// A library's list of its texts (`locale/<crate>.pot`), the value it
/// registers, and a test that the list is its code's texts:
/// `catalogue!(pub static CATALOGUE);`.
pub use zeste_macros::catalogue;

/// An application's translations of its libraries, its
/// `locale/<library>/<code>.po`: `app.translations(libraries!())`.
pub use zeste_macros::libraries;

mod messages;

/// `zeste messages` and `zeste check`'s lines on translations, as a plugin:
/// the facade's `zeste::cli::main` installs it when the feature is on.
pub use messages::Command;

#[doc(hidden)]
pub mod tr_checks;
