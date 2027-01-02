//! A site answering a request: the page found, its handler run in a
//! context of the page's language, a failure as the error page, a path
//! no page serves as the 404 page (`errors.rs`); and the problems `zeste
//! check` says.

use std::collections::HashMap;
use std::sync::Arc;

use super::call::PageCall;
use super::errors::{self, error_page};
use super::html::{Html, PageError};
use super::kept;
use super::lang::SiteLanguage;
use super::site::Pages;
use zeste::api::{Answer, Incoming, QueryParams, RouteCall};

/// The answer of a request no other route serves: a page, or the 404
/// page.
pub(super) async fn answer<L: SiteLanguage>(site: Arc<Pages<L>>, call: RouteCall) -> Answer {
    let RouteCall { state, request, .. } = call;
    // A `HEAD` is the `GET` page (the server sends no body); a method
    // that is neither a page's (`PUT`, `DELETE`) is a `405`.
    let Some(post) = page_method(&request.method) else {
        return other_method(&site, state, request).await;
    };
    // A path in another form than the site's (a trailing slash, doubled
    // slashes): a `301` to it, its query kept.
    if !post && let Some(to) = site.moved(&request.path) {
        let to = match request.query.is_empty() {
            true => to,
            false => format!("{to}?{}", request.query),
        };
        return Html::redirect_permanent(&to).into_answer();
    }
    // The link of a language menu: its language kept for `/`.
    if !post && let Some(chosen) = site.chosen(&request) {
        return chosen;
    }
    // The `Authorization` header, else the session's cookie (a form
    // posted with it must come from the site).
    let (authorization, by_cookie) = zeste::api::session::credentials(&state.services, &request);
    if let Err(refused) = zeste::api::session::check_origin(&state.services, &request, by_cookie) {
        return errors::early(&site, &state.services, &request, &refused);
    }
    let entered = async |authorization: Option<&str>| {
        let incoming = Incoming {
            authorization,
            writes: post,
            position: None,
            target: Some(zeste::api::scope::Target::of(&request)),
        };
        state.enter(incoming).await
    };
    let mut entry = entered(authorization.as_deref()).await;
    // Cookies refused (an account blocked, a secret changed): the page as
    // for anyone, the browser signed out.
    let ended = by_cookie && matches!(entry, Err(zeste::api::ApiError::Unauthorized));
    if ended {
        entry = entered(None).await;
    }
    let mut answer = match entry {
        Ok(ctx) => {
            let ctx = ctx.with_params(&QueryParams::parse(&request.query));
            served(site, state.clone(), request, ctx, post).await
        }
        Err(error) => errors::early(&site, &state.services, &request, &error),
    };
    if ended {
        zeste::api::session::sign_out(&state, &mut answer);
    }
    answer
}

/// The page of `request`, its reader known.
async fn served<L: SiteLanguage>(
    site: Arc<Pages<L>>,
    state: zeste::api::AppState,
    request: zeste::api::Request,
    ctx: zeste::api::Ctx,
    post: bool,
) -> Answer {
    if !post && let Some(home) = site.root(&ctx, &request) {
        return home;
    }
    let found = match site.find(post, &request.path) {
        Ok(found) => found,
        Err(other_method) => {
            let lang = site.lang_of(&request.path);
            let call = page_call(&site, ctx, request, "", lang, Vec::new());
            return match other_method {
                // The path is the other method's page.
                true => not_allowed(&site, call, post, !post).await,
                false => error_page(&site, call, PageError::NotFound).await,
            };
        }
    };
    let page = found.page;
    let handler = found.handler.clone();
    let call = page_call(
        &site,
        ctx,
        request.clone(),
        page.name,
        found.lang,
        found.segments,
    );
    if let Some(refusal) = super::guard::refusal(&site, page, &call, &state).await {
        return match refusal {
            Ok(html) => html.into_answer(),
            Err(error) => error_page(&site, call, error).await,
        };
    }
    let made = kept::through_store(page, call, |call| async {
        let again = call.again();
        match handler(call).await {
            Ok(html) => html.into_answer(),
            Err(error) => error_page(&site, again, error).await,
        }
    })
    .await;
    kept::finish(page, &request, made)
}

/// Whether `method` asks a form's page (`POST`) or a page to read (`GET`,
/// `HEAD`); `None` for another method, which no page answers.
fn page_method(method: &str) -> Option<bool> {
    match method.to_ascii_uppercase().as_str() {
        "GET" | "HEAD" => Some(false),
        "POST" => Some(true),
        _ => None,
    }
}

/// A request of another method than a page's: the 405 page when a page
/// has its path (its `Allow` header the methods it has), else the 404.
async fn other_method<L: SiteLanguage>(
    site: &Arc<Pages<L>>,
    state: zeste::api::AppState,
    request: zeste::api::Request,
) -> Answer {
    let get = site.find(false, &request.path).is_ok();
    let post = site.find(true, &request.path).is_ok();
    let ctx = match state
        .enter(Incoming {
            authorization: None,
            writes: false,
            position: None,
            target: None,
        })
        .await
    {
        Ok(ctx) => ctx,
        Err(error) => return errors::early(site, &state.services, &request, &error),
    };
    let lang = site.lang_of(&request.path);
    let call = page_call(site, ctx, request, "", lang, Vec::new());
    match get || post {
        true => not_allowed(site, call, get, post).await,
        false => error_page(site, call, PageError::NotFound).await,
    }
}

/// The 405 page, its `Allow` header the methods the path has: `GET,
/// HEAD` for a page to read, `POST` for a form's.
async fn not_allowed<L: SiteLanguage>(
    site: &Arc<Pages<L>>,
    call: PageCall<L>,
    get: bool,
    post: bool,
) -> Answer {
    let allow = match (get, post) {
        (true, true) => "GET, HEAD, POST",
        (true, false) => "GET, HEAD",
        _ => "POST",
    };
    let mut answer = error_page(site, call, PageError::Status(405)).await;
    answer.set_header("allow", allow);
    answer
}

fn page_call<L: SiteLanguage>(
    site: &Arc<Pages<L>>,
    ctx: zeste::api::Ctx,
    request: zeste::api::Request,
    name: &'static str,
    lang: L,
    segments: Vec<(String, String)>,
) -> PageCall<L> {
    let ctx = request_languages(ctx, &request, lang);
    PageCall {
        ctx: lang.context(ctx),
        request,
        site: site.clone(),
        name,
        lang,
        segments,
        commons: Default::default(),
    }
}

/// A site of one language (no code: [`OneLanguage`](crate::OneLanguage))
/// has the request's languages, as an API request has them: its user's,
/// its `Accept-Language`, among the application's
/// (`Application::languages`), the master last. zeste's own sentences
/// (a field required, a page not found) are then said in them: in
/// French on a site whose application's languages are `["fr"]`. A site
/// of several languages has its URL's.
fn request_languages<L: SiteLanguage>(
    ctx: zeste::api::Ctx,
    request: &zeste::api::Request,
    lang: L,
) -> zeste::api::Ctx {
    #[cfg(feature = "i18n")]
    if lang.code().is_empty() {
        return zeste::api::langs::of_request(ctx, request, None);
    }
    let _ = (request, lang);
    ctx
}

/// The problems of a site: a language without a path, a page's paths
/// with other segments, two pages of one name or one path, a page
/// without its handler.
pub(super) fn problems<L: SiteLanguage>(site: &Pages<L>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut names: HashMap<&str, usize> = HashMap::new();
    let mut paths: HashMap<(bool, String), &str> = HashMap::new();
    for page in &site.pages {
        *names.entry(page.name).or_default() += 1;
        #[cfg(feature = "cache")]
        if matches!(page.by, zeste_cache::By::Mode) {
            problems.push(format!(
                "the page `{}` is kept by mode: a page has no rule; by user, groups, everyone \
                 or a key of your own",
                page.name
            ));
        }
        if page.handler.is_none() {
            problems.push(format!(
                "the page `{}` has no handler: `.to(handler)`",
                page.name
            ));
        }
        let mut segments: Option<Vec<String>> = None;
        for (at, path) in page.paths.iter().enumerate() {
            let code = L::ALL[at].code();
            let Some(path) = path else {
                problems.push(no_path::<L>(page.name, code));
                continue;
            };
            let mut these = segment_names(path);
            these.sort();
            match &segments {
                Some(first) if *first != these => problems.push(format!(
                    "the page `{}` has other segments in `{code}` ({}) than in `{}` ({}): a URL \
                     is written with the same segments in every language",
                    page.name,
                    these.join(", "),
                    L::master().code(),
                    first.join(", ")
                )),
                Some(_) => {}
                None => segments = Some(these),
            }
            let full = format!("{}/{}", site.prefixes[at], shape(path));
            if let Some(other) = paths.insert((page.post, full.clone()), page.name)
                && other != page.name
            {
                problems.push(format!(
                    "the pages `{other}` and `{}` have one path, `{full}`: the first is answered",
                    page.name
                ));
            }
        }
    }
    for (status, _) in &site.status_pages {
        if !(400..=599).contains(status) {
            problems.push(format!(
                "the site's page for {status}: an error page is for a status from 400 to 599"
            ));
        }
    }
    for (name, count) in names {
        if count > 1 {
            problems.push(format!(
                "{count} pages are named `{name}`: a URL is written by a page's name"
            ));
        }
    }
    problems.sort();
    problems
}

/// A page without its path in `code`: a site in one language says
/// `every_path`, a site in several a path for each.
fn no_path<L: SiteLanguage>(name: &str, code: &str) -> String {
    match L::ALL.len() {
        1 => format!("the page `{name}` has no path: `.every_path(\"…\")`"),
        _ => format!(
            "the page `{name}` has no path in `{code}`: `.path(Lang::…, \"…\")` for each language"
        ),
    }
}

/// The segments' names of a path.
fn segment_names(path: &str) -> Vec<String> {
    path.split('/')
        .filter_map(|part| part.strip_prefix('{').and_then(|p| p.strip_suffix('}')))
        .map(str::to_owned)
        .collect()
}

/// A path whatever its segments' names (`a/{}/b`): two paths that match
/// the same URLs.
fn shape(path: &str) -> String {
    path.split('/')
        .map(|part| match part.starts_with('{') {
            true => "{}",
            false => part,
        })
        .collect::<Vec<_>>()
        .join("/")
}
