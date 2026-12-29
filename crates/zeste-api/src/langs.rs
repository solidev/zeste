//! The languages of an API request ([`Application::languages`]): its
//! `?lang=`, else its user's ([`Application::user_language`]), else its
//! `Accept-Language`, the master last. What `ctx.langs()` gives a
//! resource, a view or an action: a translated field answered, searched
//! and ordered in the reader's language. Book: "Translated fields".
//! [`choose`] and [`RequestLanguages`] are there without the feature
//! `i18n`: a plugin reads a request's language with them (zeste-auth).

use std::sync::Arc;

use crate::auth::Identity;
#[cfg(feature = "i18n")]
use crate::{Application, Ctx, Request};

mod chosen;

pub(crate) use chosen::Chosen;

/// The query parameter that names a request's language (`?lang=en`).
pub const PARAM: &str = "lang";

/// What finds a user's language: a code of the application's languages.
pub type UserLanguage = Arc<dyn Fn(&Identity) -> Option<String> + Send + Sync>;

/// The application's languages, a service of its state.
#[derive(Clone)]
pub struct RequestLanguages {
    /// Their codes, the master first.
    pub codes: &'static [&'static str],
    /// The user's language, when the application says how to find it.
    pub user: Option<UserLanguage>,
}

#[cfg(feature = "i18n")]
impl Application {
    /// The application's languages (its `#[derive(Languages)]` enum):
    /// every API request gets its own, in `ctx.langs()`, from `?lang=`,
    /// its user's ([`Application::user_language`]), its
    /// `Accept-Language`, the master last; its answer says
    /// `Content-Language`. Without it, the master alone.
    pub fn languages<L: zeste_query::i18n::Language>(mut self) -> Application {
        let user = self.request_languages().and_then(|l| l.user.clone());
        self.plugins.services.insert(RequestLanguages {
            codes: L::CODES,
            user,
        });
        self.extra
            .describe
            .push(Arc::new(|document| document.on_reads(parameter(L::CODES))));
        self
    }

    /// How to find a signed-in user's language (their profile, read from
    /// the identity's `data`): a code of the application's languages,
    /// which comes after `?lang=` and before `Accept-Language`. With
    /// [`Application::languages`], before or after it.
    pub fn user_language(
        mut self,
        f: impl Fn(&Identity) -> Option<String> + Send + Sync + 'static,
    ) -> Application {
        let codes = self.request_languages().map_or(&[][..], |l| l.codes);
        self.plugins.services.insert(RequestLanguages {
            codes,
            user: Some(Arc::new(f)),
        });
        self
    }

    fn request_languages(&self) -> Option<&RequestLanguages> {
        self.plugins.services.get::<RequestLanguages>()
    }
}

#[cfg(feature = "i18n")]
/// `lang`, as the OpenAPI document says it: one of `codes`.
fn parameter(codes: &[&str]) -> crate::openapi::Parameter {
    crate::openapi::Parameter::new(
        PARAM,
        serde_json::json!({ "type": "string", "enum": codes }),
    )
    .described(
        "The language of the answer's translated fields, before the user's and \
             `Accept-Language`; the answer says `Content-Language`.",
    )
}

#[cfg(feature = "i18n")]
/// `ctx` with the request's languages, when the application has some.
pub fn of_request(ctx: Ctx, request: &Request, lang: Option<&str>) -> Ctx {
    let Some(languages) = ctx.services.get::<RequestLanguages>().cloned() else {
        return ctx;
    };
    let user = match (&languages.user, &ctx.user) {
        (Some(find), Some(identity)) => find(identity),
        _ => None,
    };
    let chosen = choose(
        languages.codes,
        lang,
        user.as_deref(),
        request.header("accept-language"),
    );
    ctx.with_lang_indexes(chosen)
}

#[cfg(feature = "i18n")]
/// `Content-Language` on an answer: the request's first language, when
/// the application has languages and the answer does not say its own.
pub fn content_language(ctx: &Ctx, answer: &mut crate::Answer) {
    let Some(languages) = ctx.services.get::<RequestLanguages>() else {
        return;
    };
    let first = ctx.lang_indexes().first().copied().unwrap_or(0);
    if answer.header("content-language").is_none()
        && let Some(code) = languages.codes.get(first)
    {
        answer.set_header("content-language", code.replace('_', "-"));
    }
}

/// The places of the languages a request asks for, in order, each once,
/// the master (`0`) last: `lang`, then `user`, then `accept` by its `q`.
/// None after the master: its text is never missing.
pub fn choose(
    codes: &[&str],
    lang: Option<&str>,
    user: Option<&str>,
    accept: Option<&str>,
) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    let mut add = |code: &str| {
        if let Some(at) = find(codes, code)
            && !out.contains(&at)
        {
            out.push(at);
        }
    };
    for code in lang.into_iter().chain(user) {
        add(code);
    }
    for code in accepted(accept.unwrap_or("")) {
        add(&code);
    }
    match out.iter().position(|at| *at == 0) {
        Some(master) => out.truncate(master + 1),
        None => out.push(0),
    }
    out
}

/// The place of `code` among `codes`: as written, lower-cased with `_`
/// for `-` (`pt-BR` is `pt_br`), else its first part (`en-GB` is `en`).
fn find(codes: &[&str], code: &str) -> Option<usize> {
    let code = code.trim().to_ascii_lowercase().replace('-', "_");
    let base = code.split('_').next().unwrap_or("");
    codes
        .iter()
        .position(|c| *c == code)
        .or_else(|| codes.iter().position(|c| *c == base))
}

/// The languages of an `Accept-Language`, the best first (by `q`, then
/// as written); `*` and `q=0` left out.
fn accepted(header: &str) -> Vec<String> {
    let mut ranked: Vec<(f32, usize, String)> = Vec::new();
    for (at, part) in header.split(',').enumerate() {
        let mut pieces = part.split(';');
        let code = pieces.next().unwrap_or("").trim();
        let q = pieces
            .filter_map(|p| p.trim().strip_prefix("q="))
            .find_map(|q| q.parse::<f32>().ok())
            .unwrap_or(1.0);
        if !code.is_empty() && code != "*" && q > 0.0 {
            ranked.push((q, at, code.to_owned()));
        }
    }
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    ranked.into_iter().map(|(_, _, code)| code).collect()
}

#[cfg(test)]
mod tests {
    use super::choose;

    const CODES: &[&str] = &["fr", "en", "es", "pt_br"];

    #[test]
    fn the_languages_of_a_request() {
        assert_eq!(choose(CODES, None, None, None), [0]);
        assert_eq!(choose(CODES, None, None, Some("en-GB,en;q=0.8")), [1, 0]);
        assert_eq!(choose(CODES, Some("es"), None, Some("en")), [2, 1, 0]);
        assert_eq!(choose(CODES, Some("xx"), Some("en"), None), [1, 0]);
        assert_eq!(
            choose(CODES, None, None, Some("de;q=0.9, es;q=0.5, pt-BR, *")),
            [3, 2, 0]
        );
        // The master asked first: nothing after it.
        assert_eq!(choose(CODES, None, None, Some("fr, en")), [0]);
        assert_eq!(choose(CODES, None, None, Some("en;q=0")), [0]);
    }
}
