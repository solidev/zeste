//! A site's error answers: HTML for a browser (the application's page for
//! the status, else its error page, else a bare page), JSON for a client
//! that asks for JSON (the API's body for the status), as `Accept` says
//! or a path under [`Pages::json_under`](super::Pages::json_under) does.

use super::call::PageCall;
use super::html::{Html, PageError};
use super::lang::SiteLanguage;
use super::site::Pages;
use zeste::api::{Answer, ApiError, Request};

/// The answer of `error`: the path's redirect (a 404 the redirects table
/// knows), else the JSON error or the error page; the failure logged.
pub(super) async fn error_page<L: SiteLanguage>(
    site: &Pages<L>,
    call: PageCall<L>,
    error: PageError,
) -> Answer {
    if error == PageError::NotFound
        && let Some(redirects) = call.ctx.service::<super::Redirects>()
        && let Some(moved) = redirects.answer(&call.ctx.db, &call.request.path).await
    {
        return moved;
    }
    if let PageError::Internal(why) = &error {
        tracing::error!(target: "zeste::pages", "the page `{}` failed: {why}", call.name);
    }
    let status = error.status();
    if wants_json(site, &call.request) {
        return varied(worded(site, json_error(status, &call), call.lang()));
    }
    let page = site
        .status_pages
        .iter()
        .find(|(s, _)| *s == status)
        .map(|(_, page)| page.clone())
        .or_else(|| site.error.clone());
    let html = match page {
        Some(page) => page(call, error).await,
        None => plain(status),
    };
    varied(html.status(status).into_answer())
}

/// An error answered before a page's call is made (the origin refused,
/// the credentials wrong): JSON, or a bare page.
pub(super) fn early<L: SiteLanguage>(
    site: &Pages<L>,
    services: &zeste::api::Services,
    request: &Request,
    error: &ApiError,
) -> Answer {
    let lang = site.lang_of(&request.path);
    match wants_json(site, request) {
        true => {
            let spoken = Early::of(services, request, lang);
            varied(worded(site, Answer::error_in(error, &spoken), lang))
        }
        false => varied(plain(error.status()).into_answer()),
    }
}

/// The language of an error answered before a page's call: its path's,
/// or, on a site of one language, the request's (its `Accept-Language`
/// among the application's languages), as a page's call would have.
struct Early {
    index: usize,
    code: &'static str,
    libraries: Option<&'static zeste::query::translate::library::Libraries>,
}

impl Early {
    fn of<L: SiteLanguage>(services: &zeste::api::Services, request: &Request, lang: L) -> Early {
        let libraries = services
            .get::<zeste::api::Translations>()
            .and_then(|t| t.libraries);
        let (index, code) = match lang.code() {
            "" => requested(services, request),
            code => (lang.index(), code),
        };
        Early {
            index,
            code,
            libraries,
        }
    }
}

/// The request's language among the application's: its place and code
/// (the master, or none without languages).
fn requested(services: &zeste::api::Services, request: &Request) -> (usize, &'static str) {
    #[cfg(feature = "i18n")]
    if let Some(languages) = services.get::<zeste::api::langs::RequestLanguages>() {
        let accept = request.header("accept-language");
        let chosen = zeste::api::langs::choose(languages.codes, None, None, accept);
        let index = chosen.first().copied().unwrap_or(0);
        return (index, languages.codes.get(index).copied().unwrap_or(""));
    }
    let _ = (services, request);
    (0, "")
}

impl zeste::query::translate::HasLanguage for Early {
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

/// `Vary: Accept`: the same URL answers HTML or JSON.
fn varied(mut answer: Answer) -> Answer {
    answer.set_header("vary", "Accept");
    answer
}

/// Does the request want its error in JSON? A path under one of the
/// site's `json_under` prefixes; or an `Accept` that ranks a JSON type
/// (`application/json`, `…/…+json`) above HTML (`text/html`,
/// `application/xhtml+xml`): by its `q`, else the first named. No
/// `Accept`, or `*/*` alone: HTML.
pub(super) fn wants_json<L: SiteLanguage>(site: &Pages<L>, request: &Request) -> bool {
    let path = request.path.as_str();
    if site
        .json_under
        .iter()
        .any(|prefix| path == prefix || path.starts_with(&format!("{prefix}/")))
    {
        return true;
    }
    let Some(accept) = request.header("accept") else {
        return false;
    };
    let (mut json, mut html): (Ranked, Ranked) = (None, None);
    for (at, part) in accept.split(',').enumerate() {
        let mut pieces = part.split(';');
        let media = pieces.next().unwrap_or("").trim().to_ascii_lowercase();
        let q = pieces
            .filter_map(|p| p.trim().strip_prefix("q="))
            .find_map(|q| q.parse::<f32>().ok())
            .unwrap_or(1.0);
        let better = |best: Ranked| best.is_none_or(|(b, _)| q > b);
        if (media == "application/json" || media.ends_with("+json")) && better(json) {
            json = Some((q, at));
        }
        if (media == "text/html" || media == "application/xhtml+xml") && better(html) {
            html = Some((q, at));
        }
    }
    match (json, html) {
        (Some((jq, _)), None) => jq > 0.0,
        (Some((jq, ja)), Some((hq, ha))) => jq > hq || (jq == hq && ja < ha),
        _ => false,
    }
}

/// A JSON error whose `detail` the application words in `lang`
/// ([`Pages::json_detail`](super::Pages::json_detail)); as it is
/// otherwise.
fn worded<L: SiteLanguage>(site: &Pages<L>, mut answer: Answer, lang: L) -> Answer {
    let words = site.json_detail.as_ref();
    if let Some(detail) = words.and_then(|words| words(answer.status, lang)) {
        answer.body = serde_json::json!({ "detail": detail })
            .to_string()
            .into_bytes();
    }
    answer
}

/// A media type's best `q` in an `Accept`, and where it is named.
type Ranked = Option<(f32, usize)>;

/// The API's JSON error for `status`: DRF's body, zeste's sentence in the
/// page's language (`Not found.`, `Pas trouvé.`).
fn json_error<L: SiteLanguage>(status: u16, call: &PageCall<L>) -> Answer {
    let error = match status {
        401 => ApiError::Unauthorized,
        403 => ApiError::Forbidden,
        404 => ApiError::NotFound,
        405 => ApiError::MethodNotAllowed(Vec::new()),
        _ => ApiError::Response(
            status,
            serde_json::json!({ "detail": format!("{}.", reason(status)) }),
        ),
    };
    Answer::error_in(&error, call)
}

/// A status's reason, in English.
pub(super) fn reason(status: u16) -> &'static str {
    match status {
        400 => "Bad request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not found",
        405 => "Method not allowed",
        410 => "Gone",
        429 => "Too many requests",
        503 => "Service unavailable",
        500..=599 => "Server error",
        _ => "Error",
    }
}

/// A bare page of a status, in English: what answers without a page of
/// the site's own.
pub(super) fn plain(status: u16) -> Html {
    let text = reason(status);
    Html {
        status,
        headers: Vec::new(),
        body: format!("<!doctype html><title>{text}</title><h1>{text}</h1>"),
    }
}
