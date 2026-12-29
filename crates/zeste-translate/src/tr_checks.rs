//! The compile errors of `tr!` and `#[derive(HasLanguage)]`, as
//! doctests: a baseline that compiles, then each mistake. Hidden from the
//! documentation; `tests/errors.rs` (in zeste) holds each to its
//! `// error:` comment, built with the feature `translate` and this
//! crate's `locale/` (zeste's workspace says `languages = ["fr", "en",
//! "es"]`: French is the master).
//!
//! The baseline:
//!
//! ```
//! #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! pub enum Lang { Fr, En, Es }
//! use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Bonjour {name}", name = "Ada");
//! ```
//!
//! A value the text names, not given:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Bonjour {name}");
//! // error: `{name}` is in the text, and no value gives it: `name = …` after the text
//! ```
//!
//! A value no text names:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Ingrédients", name = "Ada");
//! // error: the value `name` is in no text: a value is named in the text or a translation (`{name}`)
//! ```
//!
//! A translation that names a value the text does not give
//! (`locale/en.po`: `msgstr "A mistake in {nom}"`):
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Une erreur");
//! // error: `{nom}` is in the `en` translation (locale/en.po
//! ```
//!
//! A brace without its pair:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Un { seul");
//! // error: a `{` without its `}` in `Un { seul`: write `{{` for a brace
//! ```
//!
//! A plural without its count:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Un seul pain", "Plusieurs pains", k = 2);
//! // error: a plural is counted by a value named `n` or `count`
//! ```
//!
//! A count that is not an integer:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "{n} pain restant", "{n} pains restants", n = "two");
//! // error: a plural's count is an integer, and `str` is not one
//! ```
//!
//! A plural form missing (`locale/es.po` gives one, its `Plural-Forms`
//! says two):
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::Es, "{n} erreur", "{n} erreurs", n = 2);
//! // error: the `es` translation of `{n} erreur` has 1 form, and the `Plural-Forms` of locale/es.po says 2
//! ```
//!
//! A text whose entry is a plural:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, "Pas un pluriel");
//! // error: `Pas un pluriel` is not a plural, and its entry in locale/en.po
//! ```
//!
//! An id the master's catalogue does not have:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, id = "accueil.absent");
//! // error: the id `accueil.absent` is not in locale/fr.po, the master's (`fr`)
//! ```
//!
//! An id without its text there:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, id = "accueil.vide");
//! // error: the id `accueil.vide` has no text in locale/fr.po
//! ```
//!
//! A text given as an id:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, id = "Accueil, intro");
//! // error: `Accueil, intro` is not an id: an id is a dotted name (`home.intro`)
//! ```
//!
//! Something that does not say a language:
//!
//! ```compile_fail
//! # // features: translate
//! # use zeste::translate::tr;
//! let _ = tr!("en", "Ingrédients");
//! // error: `str` does not say a language
//! ```
//!
//! A struct that derives `HasLanguage` without a field that says it:
//!
//! ```compile_fail
//! # // features: translate
//! #[derive(zeste::translate::HasLanguage)]
//! struct Template { title: String }
//! // error: `HasLanguage` is derived on a struct with a field that says the language
//! ```
//!
//! A message without its `#[msg]`:
//!
//! ```compile_fail
//! # // features: translate
//! #[derive(zeste::translate::Translate)]
//! enum Stock {
//!     #[msg("Ingrédients")]
//!     Title,
//!     Empty,
//! }
//! // error: each message says its text: a message is `#[msg("text")]`
//! ```
//!
//! A placeholder no field gives:
//!
//! ```compile_fail
//! # // features: translate
//! #[derive(zeste::translate::Translate)]
//! enum Hello {
//!     #[msg("Bonjour {name}")]
//!     Named { nom: String },
//! }
//! // error: `{name}` is in the text, and no value gives it
//! ```
//!
//! A count that names no field:
//!
//! ```compile_fail
//! # // features: translate
//! #[derive(zeste::translate::Translate)]
//! enum Stock {
//!     #[msg("{n} pain restant", plural = "{n} pains restants", count = left)]
//!     Left { n: u32 },
//! }
//! // error: `count = left`: no field `left`
//! ```
//!
//! An id given a plural text:
//!
//! ```compile_fail
//! # // features: translate
//! #[derive(zeste::translate::Translate)]
//! enum Stock {
//!     #[msg(id = "accueil.intro", plural = "x")]
//!     Intro,
//! }
//! // error: an id has no `plural`: a counted id is `#[msg(id = "…", count = field)]`
//! ```
//!
//! An id counted where its entry is not:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, id = "accueil.intro", n = 2);
//! // error: the id `accueil.intro` is counted here, and its entry in locale/fr.po
//! ```
//!
//! A counted id without its count:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, id = "accueil.retard");
//! // error: the id `accueil.retard` is counted in locale/fr.po
//! ```
//!
//! An id given a second text:
//!
//! ```compile_fail
//! # // features: translate
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
//! # pub enum Lang { Fr, En, Es }
//! # use zeste::translate::tr;
//! let _ = tr!(Lang::En, id = "accueil.retard", "plural", n = 2);
//! // error: an id has no second text: a counted id is `tr!(lang, id = "…", n = count)`
//! ```
