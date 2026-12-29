//! The API's documentation, served (zeste's feature `docs`, the crate `zeste-docs`, which `zeste` re-exports as `zeste::docs`): the OpenAPI document
//! and a page that shows it, [Scalar](https://scalar.com).
//!
//! ```ignore
//! # // from: examples/services/src/lib.rs#docs
//! // /docs (Scalar) and /openapi.json.
//! .with(zeste::docs::Docs::from_env()?)
//! ```
//!
//! - `GET /openapi.json`: the OpenAPI document;
//! - `GET /openapi/<domain>.json`: one domain's (or a plugin's group's,
//!   `auth`);
//! - `GET /docs`: the page, every domain, grouped by domain;
//! - `GET /docs/<domain>`: the page on one domain.
//!
//! **The document depends on who asks** (by default, [`Docs::filtered`]):
//! it holds only the operations the rules let the request's user call,
//! and the fields they may read. An anonymous request sees what `anyone`
//! may call. [`Docs::full`] serves the whole document to everyone, as
//! `zeste openapi` writes it; `ZESTE_DOCS=full` or `ZESTE_DOCS=filtered`
//! overrides the application's choice ([`Docs::from_env`]).
//!
//! The page has a field for a token (zeste-auth's `access`, from `POST
//! /auth/token`): it is kept in the browser's tab (`sessionStorage`), the
//! documents are fetched with it (`Authorization: Bearer …`), and Scalar's
//! "try it" sends it. The page itself needs no credentials.
//!
//! Scalar's script comes from a CDN, at a pinned version
//! ([`SCALAR_URL`], checked by its hash); [`Docs::scalar`] or
//! `ZESTE_DOCS_SCALAR_URL` point elsewhere (a copy of your own). Its
//! buttons that sell a service, its AI agent and its telemetry are off.
//!
//! The page follows the application's trailing slash (`/docs/` and
//! `/docs/network/` under
//! [`TrailingSlash::Always`]), its
//! links too; the documents do not (`/openapi.json`, a file's name).
//!
//! The plugin's routes are not in the OpenAPI document: they serve it.

// What the derives and helpers write, `::zeste::…`, is zeste's core: this
// crate is a plugin outside it (the book, "Plugins").
extern crate zeste_core as zeste;

use std::sync::Arc;

use serde_json::{Value, json};

use zeste::api::openapi::Documents;
use zeste::api::{
    Answer, ApiError, AppState, Identity, OpenApi, Plugin, Route, RouteCall, Setup, TrailingSlash,
};

/// Scalar's script, at the version zeste was tried with.
pub const SCALAR_URL: &str =
    "https://cdn.jsdelivr.net/npm/@scalar/api-reference@1.86.1/dist/browser/standalone.js";

/// The hash of [`SCALAR_URL`]'s file (Subresource Integrity): a file
/// changed on the CDN is not run.
const SCALAR_INTEGRITY: &str =
    "sha384-v1p/+OBXCeOjkLrNN8uhg7ZOlv9i0cnHZzvLyo2n6tk/P+xsqdL3Lqj89PT3V1Ly";

/// Which document is served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Serving {
    /// The operations and fields the request's user may call and read.
    Filtered,
    /// Every operation, to everyone.
    Full,
}

/// The docs plugin: see the [module](self).
#[derive(Debug, Clone)]
pub struct Docs {
    page: String,
    openapi: String,
    serving: Serving,
    /// `ZESTE_DOCS`, which wins over [`Docs::full`] and [`Docs::filtered`].
    serving_env: Option<Serving>,
    scalar: String,
    scalar_env: Option<String>,
}

impl Default for Docs {
    fn default() -> Self {
        Docs::new()
    }
}

impl Docs {
    /// The page at `/docs`, the documents at `/openapi.json` and
    /// `/openapi/<domain>.json`, filtered by who asks.
    pub fn new() -> Docs {
        Docs {
            page: "/docs".to_owned(),
            openapi: "/openapi".to_owned(),
            serving: Serving::Filtered,
            serving_env: None,
            scalar: SCALAR_URL.to_owned(),
            scalar_env: None,
        }
    }

    /// The same, with what the environment says:
    ///
    /// - `ZESTE_DOCS`: `filtered` or `full`, over what the application
    ///   chose;
    /// - `ZESTE_DOCS_SCALAR_URL`: where Scalar's script is.
    ///
    /// A variable set to nothing is one not set. Another value of
    /// `ZESTE_DOCS` is refused, in words.
    pub fn from_env() -> Result<Docs, String> {
        let mut docs = Docs::new();
        docs.serving_env = match zeste::db::settings::text("ZESTE_DOCS").as_deref() {
            None => None,
            Some("filtered") => Some(Serving::Filtered),
            Some("full") => Some(Serving::Full),
            Some(other) => {
                return Err(format!(
                    "ZESTE_DOCS={other}: zeste reads `filtered` (each user's document) or `full` \
                     (every operation, to everyone)"
                ));
            }
        };
        docs.scalar_env = zeste::db::settings::text("ZESTE_DOCS_SCALAR_URL");
        Ok(docs)
    }

    /// The page's path: `/docs` by default; one domain's is under it
    /// (`/docs/network`).
    pub fn path(mut self, path: &str) -> Docs {
        self.page = trimmed(path);
        self
    }

    /// Where the documents are: `/openapi` by default, for
    /// `/openapi.json` and `/openapi/<domain>.json`.
    pub fn openapi(mut self, path: &str) -> Docs {
        self.openapi = trimmed(path);
        self
    }

    /// Every operation, to everyone: the whole document, as `zeste
    /// openapi` writes it. `ZESTE_DOCS=filtered` overrides it.
    pub fn full(mut self) -> Docs {
        self.serving = Serving::Full;
        self
    }

    /// Each user's document (the default): what the rules let them call
    /// and read. `ZESTE_DOCS=full` overrides it.
    pub fn filtered(mut self) -> Docs {
        self.serving = Serving::Filtered;
        self
    }

    /// Scalar's script from elsewhere: a copy of your own, another
    /// version. `ZESTE_DOCS_SCALAR_URL` overrides it.
    pub fn scalar(mut self, url: &str) -> Docs {
        self.scalar = url.to_owned();
        self
    }

    /// What is served, the environment's choice first.
    pub fn serving(&self) -> Serving {
        self.serving_env.unwrap_or(self.serving)
    }
}

/// A path without its trailing `/`, with its leading one.
fn trimmed(path: &str) -> String {
    format!("/{}", path.trim_matches('/'))
}

/// The user a request is, by its `Authorization` header; a 401 for
/// credentials that are wrong.
async fn user(call: &RouteCall) -> Result<Option<Identity>, ApiError> {
    let (authorization, _) = zeste::api::session::credentials(&call.state.services, &call.request);
    call.state
        .auth
        .authenticate(&call.state.db, authorization.as_deref())
        .await
}

/// The application's documents, when it describes its API
/// ([`OpenApi`] among its services).
fn documents(state: &AppState) -> Option<&Documents> {
    state.services.get::<OpenApi>().map(OpenApi::documents)
}

/// A document as an answer: never kept by a cache shared between users.
fn document_answer(document: &Value) -> Answer {
    let mut answer = Answer::value(200, document);
    answer.set_header("cache-control", "private, no-store");
    answer.set_header("vary", "authorization");
    answer
}

/// The application's trailing slash, as its state has it.
fn slash_of(state: &AppState) -> TrailingSlash {
    state
        .services
        .get::<TrailingSlash>()
        .copied()
        .unwrap_or_default()
}

/// The document of `domain` (all of them with none), as `serving` says,
/// for the request's user.
async fn document(call: RouteCall, serving: Serving, domain: Option<String>) -> Answer {
    let Some(documents) = documents(&call.state) else {
        return Answer::error(&ApiError::NotFound);
    };
    let user = match serving {
        Serving::Full => None,
        Serving::Filtered => match user(&call).await {
            Ok(user) => Some(user),
            Err(error) => return Answer::error(&error),
        },
    };
    let document = match (domain, user) {
        (None, None) => Some(documents.full().clone()),
        (None, Some(user)) => Some(documents.for_user(user.as_ref())),
        (Some(domain), None) => documents.domain(&domain),
        (Some(domain), Some(user)) => documents.domain_for_user(&domain, user.as_ref()),
    };
    match document {
        Some(document) => document_answer(&document),
        None => Answer::error(&ApiError::NotFound),
    }
}

/// The page, on every domain or on one.
fn page(
    docs: &Docs,
    documents: &Documents,
    title: &str,
    domain: Option<&str>,
    slash: TrailingSlash,
) -> Answer {
    let scalar = docs.scalar_env.as_deref().unwrap_or(&docs.scalar);
    let integrity = match scalar == SCALAR_URL {
        true => format!(" integrity=\"{SCALAR_INTEGRITY}\" crossorigin=\"anonymous\""),
        false => String::new(),
    };
    let domains: Vec<Value> = documents
        .domains()
        .iter()
        .map(|(name, title)| json!({ "name": name, "title": title }))
        .collect();
    let source = match domain {
        Some(domain) => format!("{}/{domain}.json", docs.openapi),
        None => format!("{}.json", docs.openapi),
    };
    let config = json!({
        "page": docs.page,
        // What the links to the pages end with: the application's
        // trailing slash.
        "slash": match slash {
            TrailingSlash::Always => "/",
            TrailingSlash::Never => "",
        },
        "source": source,
        "domain": domain,
        "domains": domains,
    });
    // `</` would end the script: JSON may say it `<\/`.
    let config = config.to_string().replace("</", "<\\/");
    let html = PAGE
        .replace("{{title}}", &escape(title))
        .replace("{{scalar}}", &escape(scalar))
        .replace("{{integrity}}", &integrity)
        .replace("{{config}}", &config);
    let mut answer = Answer::new(200);
    answer.set_header("content-type", "text/html; charset=utf-8");
    answer.set_header("cache-control", "no-cache");
    answer.body = html.into_bytes();
    answer
}

/// Text made safe in HTML, in an attribute too.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl Plugin for Docs {
    fn install(self, setup: &mut Setup<'_>) {
        setup.variables(&["ZESTE_DOCS", "ZESTE_DOCS_SCALAR_URL"]);
        let docs = Arc::new(self);
        document_routes(setup, &docs);
        page_routes(setup, &docs);
    }
}

/// The documents' routes: `/openapi.json`, and `/openapi/<domain>.json`.
fn document_routes(setup: &mut Setup<'_>, docs: &Docs) {
    let serving = docs.serving();
    setup.route(Route::get(&format!("{}.json", docs.openapi), move |call| {
        document(call, serving, None)
    }));
    setup.route(Route::get(&format!("{}/*", docs.openapi), move |call| {
        let domain = call
            .rest
            .as_deref()
            .and_then(|rest| rest.strip_suffix(".json"))
            .filter(|name| !name.is_empty() && !name.contains('/'))
            .map(str::to_owned);
        async move {
            match domain {
                Some(domain) => document(call, serving, Some(domain)).await,
                None => Answer::error(&ApiError::NotFound),
            }
        }
    }));
}

/// The pages' routes: `/docs`, and `/docs/<domain>`, both following the
/// application's trailing slash.
fn page_routes(setup: &mut Setup<'_>, docs: &Arc<Docs>) {
    let on_page = docs.clone();
    setup.route(
        Route::get(&docs.page, move |call| {
            let docs = on_page.clone();
            async move {
                match documents(&call.state) {
                    Some(documents) => {
                        let title = documents.full()["info"]["title"].as_str().unwrap_or("API");
                        page(&docs, documents, title, None, slash_of(&call.state))
                    }
                    None => Answer::error(&ApiError::NotFound),
                }
            }
        })
        .follows_trailing_slash(),
    );
    let on_domain = docs.clone();
    setup.route(
        Route::get(&format!("{}/*", docs.page), move |call| {
            let docs = on_domain.clone();
            async move { domain_page(&docs, &call) }
        })
        .follows_trailing_slash(),
    );
}

/// The page on the domain the request's path names after the page's; a
/// 404 for a name no domain has.
fn domain_page(docs: &Docs, call: &RouteCall) -> Answer {
    let Some(documents) = documents(&call.state) else {
        return Answer::error(&ApiError::NotFound);
    };
    let name = call.rest.as_deref().unwrap_or("").trim_matches('/');
    let Some((name, title)) = documents
        .domains()
        .into_iter()
        .find(|(domain, _)| *domain == name)
    else {
        return Answer::error(&ApiError::NotFound);
    };
    let app = documents.full()["info"]["title"].as_str().unwrap_or("API");
    let slash = slash_of(&call.state);
    page(
        docs,
        documents,
        &format!("{app}: {title}"),
        Some(name),
        slash,
    )
}

/// The page: a bar with the domains and the token, and Scalar below,
/// given the document the bar fetched with the token.
const PAGE: &str = include_str!("page.html");
