//! The language of the request a route of the plugin answers: its
//! `?lang=`, else its `Accept-Language`, among the application's
//! languages (`Application::languages`), the master last; none without
//! them (zeste-auth's English). Set around each route's handler
//! ([`scope`]), read by its answers and mails ([`current`]).

use zeste::api::RouteCall;
use zeste::api::langs::{RequestLanguages, choose};
use zeste::query::translate::HasLanguage;

/// A request's language: its place in the application's languages, its
/// code.
#[derive(Debug, Clone, Copy)]
pub struct Language {
    index: usize,
    code: &'static str,
    /// The application's translations of its libraries.
    libraries: Option<&'static zeste::query::translate::library::Libraries>,
}

impl HasLanguage for Language {
    fn language_index(&self) -> usize {
        self.index
    }

    fn language_code(&self) -> &'static str {
        self.code
    }

    fn translations(&self) -> Option<&'static zeste::query::translate::library::Libraries> {
        self.libraries
    }
}

tokio::task_local! {
    static LANGUAGE: Language;
}

/// No language said: zeste-auth's English.
const NONE: Language = Language {
    index: 0,
    code: "",
    libraries: None,
};

/// The language of `call`.
pub fn of(call: &RouteCall) -> Language {
    let known = call.state.services.get::<zeste::api::Translations>();
    let libraries = known.and_then(|t| t.libraries);
    let Some(languages) = call.state.services.get::<RequestLanguages>() else {
        return Language { libraries, ..NONE };
    };
    let lang = form_urlencoded::parse(call.request.query.as_bytes())
        .find(|(name, _)| name == zeste::api::langs::PARAM)
        .map(|(_, value)| value.into_owned());
    let accept = call.request.header("accept-language");
    let index = choose(languages.codes, lang.as_deref(), None, accept)
        .first()
        .copied()
        .unwrap_or(0);
    let code = languages.codes.get(index).copied().unwrap_or("");
    Language {
        index,
        code,
        libraries,
    }
}

/// The language `one` says: a page's.
#[cfg(feature = "pages")]
pub fn like(one: &dyn HasLanguage) -> Language {
    Language {
        index: one.language_index(),
        code: one.language_code(),
        libraries: one.translations(),
    }
}

/// `answer` run in the language `lang` (a request's: [`of`]).
pub async fn scope<F: Future>(lang: Language, answer: F) -> F::Output {
    LANGUAGE.scope(lang, answer).await
}

/// The language of the request being answered (none outside a route).
pub fn current() -> Language {
    LANGUAGE.try_with(|lang| *lang).unwrap_or(NONE)
}
