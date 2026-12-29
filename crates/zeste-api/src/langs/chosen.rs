//! [`Chosen`]: a request's language when its context is not there to say it.

/// A request's language read from the request alone (its `?lang=`, its
/// `Accept-Language`), for an answer written before its context exists or
/// when it could not be made (a `401`, a `429`): its place, its code; none
/// without the application's languages.
pub(crate) struct Chosen {
    index: usize,
    code: &'static str,
    /// The application's translations of its libraries.
    libraries: Option<&'static zeste_query::translate::library::Libraries>,
}

impl Chosen {
    /// The language of `call`: its context's when it has one, else its
    /// request's.
    pub(crate) fn of_call(call: &crate::Call<'_>) -> Chosen {
        use zeste_query::translate::HasLanguage;
        if let Ok(ctx) = call.ctx {
            let (index, code) = (ctx.language_index(), ctx.language_code());
            let libraries = ctx.translations();
            return Chosen {
                index,
                code,
                libraries,
            };
        }
        let accept = call.request.header("accept-language");
        let lang = crate::params::RawParams::value(call.params, super::PARAM);
        Chosen::of(&call.state.services, lang, accept)
    }

    /// The language of a request read from it alone (its query string,
    /// its headers), before anything else of it is: a body too large, a
    /// refused origin.
    pub(crate) fn of_request(services: &crate::Services, request: &crate::Request) -> Chosen {
        let params = crate::params::QueryParams::parse(&request.query);
        let lang = crate::params::RawParams::value(&params, super::PARAM);
        Chosen::of(services, lang, request.header("accept-language"))
    }

    /// The language a request's `?lang=` and `Accept-Language` choose
    /// among the application's.
    fn of(services: &crate::Services, lang: Option<&str>, accept: Option<&str>) -> Chosen {
        let libraries = services
            .get::<crate::app::Translations>()
            .and_then(|t| t.libraries);
        let Some(languages) = services.get::<super::RequestLanguages>() else {
            return Chosen {
                index: 0,
                code: "",
                libraries,
            };
        };
        let chosen = super::choose(languages.codes, lang, None, accept);
        let index = chosen.first().copied().unwrap_or(0);
        let code = languages.codes.get(index).copied().unwrap_or("");
        Chosen {
            index,
            code,
            libraries,
        }
    }
}

impl zeste_query::translate::HasLanguage for Chosen {
    fn language_index(&self) -> usize {
        self.index
    }

    fn language_code(&self) -> &'static str {
        self.code
    }

    fn translations(&self) -> Option<&'static zeste_query::translate::library::Libraries> {
        self.libraries
    }
}
