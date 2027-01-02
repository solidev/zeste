//! Requests served without a web framework: zeste's own routing of every
//! route it mounts (the resources' operations and actions, the views', the
//! plugins' routes) to [`call::handle`], in process. What the tests'
//! client calls ([`Application::dispatcher`]).
//!
//! It routes as axum does: a segment written out wins over a `{segment}`,
//! which wins over a tail (`/media/*`); a path served for other methods is
//! a 405, a path not served a 404. A path ends with a `/` or not as its
//! route's does ([`TrailingSlash`](crate::TrailingSlash)): the other form
//! is a 404, as on both frameworks.
//!
//! An application with routes of its own in axum (`.axum(..)`) has its
//! router answer what zeste's routes do not (`own.rs`). Not served: the
//! routes given to `.actix(..)`, which need actix-web's runtime, and what a
//! framework's middleware adds to zeste's routes (CORS).

#[cfg(feature = "axum")]
mod own;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use crate::auth::AppState;
use crate::call::{self, Answer, Operation, Request};
use crate::plugin::{Route, RouteCall};
use crate::serve::{Kind, Served};
use crate::view::Segments;
use crate::{Application, Method};

/// Every route of an application, to serve requests in process.
#[derive(Clone)]
pub struct Dispatcher {
    routes: Arc<[Entry]>,
    /// What answers a path no route serves ([`Setup::fallback`](crate::Setup::fallback)).
    fallback: Option<crate::plugin::RouteFn>,
    /// The routes of `.axum(..)`, when there are some.
    #[cfg(feature = "axum")]
    own: Option<own::Own>,
}

#[derive(Clone)]
enum Target {
    Served(Arc<dyn Served>, Operation),
    Route(Route),
}

#[derive(Clone)]
struct Entry {
    method: Method,
    parts: Vec<Part>,
    /// A path that ends with `/*`: what is below it.
    tail: bool,
    /// A path that ends with `/` (`/stations/`): the request's must too,
    /// and one without it must not.
    slash: bool,
    target: Target,
}

#[derive(Clone)]
enum Part {
    Literal(String),
    Segment(String),
}

/// How a path matched an entry: the segments it named, the tail.
struct Matched {
    rank: Vec<u8>,
    captured: Vec<(String, String)>,
    rest: Option<String>,
}

impl Entry {
    fn new(method: Method, url: &str, target: Target) -> Entry {
        let (url, tail) = match url.strip_suffix("/*") {
            Some(prefix) => (prefix, true),
            None => (url, false),
        };
        let slash = !tail && ends_with_slash(url);
        let parts = url
            .split('/')
            .filter(|part| !part.is_empty())
            .map(
                |part| match part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
                    Some(name) => Part::Segment(name.to_owned()),
                    None => Part::Literal(part.to_owned()),
                },
            )
            .collect();
        Entry {
            method,
            parts,
            tail,
            slash,
            target,
        }
    }

    /// Whether `path` (its parts, and whether it ends with `/`) is one
    /// this entry serves.
    fn matches(&self, path: &[&str], slashed: bool) -> Option<Matched> {
        let fixed = self.parts.len();
        let fits = match self.tail {
            true => path.len() > fixed,
            false => path.len() == fixed && slashed == self.slash,
        };
        if !fits {
            return None;
        }
        let mut matched = Matched {
            rank: Vec::with_capacity(fixed + 1),
            captured: Vec::new(),
            rest: None,
        };
        for (part, sent) in self.parts.iter().zip(path) {
            match part {
                Part::Literal(literal) if literal == sent => matched.rank.push(0),
                Part::Literal(_) => return None,
                Part::Segment(name) => {
                    matched.rank.push(1);
                    matched.captured.push((name.clone(), decode(sent)));
                }
            }
        }
        if self.tail {
            matched.rank.push(2);
            // With its trailing `/`, as axum and actix-web give it.
            let mut rest = path[fixed..].join("/");
            if slashed {
                rest.push('/');
            }
            matched.rest = Some(rest);
        }
        Some(matched)
    }
}

/// Whether a path ends with a `/` (the root `/` aside).
fn ends_with_slash(path: &str) -> bool {
    path.len() > 1 && path.ends_with('/')
}

/// A segment of a URL, its `%xx` decoded.
fn decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1), bytes.get(i + 2)) {
            (b'%', Some(&h), Some(&l)) if hex(h).is_some() && hex(l).is_some() => {
                out.push(((hex(h).unwrap_or(0) << 4) | hex(l).unwrap_or(0)) as u8);
                i += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Application {
    /// The routes zeste mounts, served in process: see [`Dispatcher`].
    pub fn dispatcher(&self) -> Dispatcher {
        let mut routes = Vec::new();
        // As actix-web mounts them: the plugins' routes, the views, the
        // resources (the rank decides first, as axum does); each in the
        // form its trailing slash says.
        for route in self.mounted_routes() {
            routes.push(Entry::new(
                route.method,
                &route.path,
                Target::Route(route.clone()),
            ));
        }
        let mut mounted: Vec<_> = self
            .mounted_in_form()
            .filter(|(m, _)| m.served.kind() != Kind::Resource)
            .collect();
        mounted.extend(
            self.mounted_in_form()
                .filter(|(m, _)| m.served.kind() == Kind::Resource),
        );
        for (mounted, slash) in mounted {
            let served = &mounted.served;
            for route in crate::serve::routes(served.as_ref(), slash) {
                routes.push(Entry::new(
                    route.method,
                    &route.url,
                    Target::Served(served.clone(), route.operation),
                ));
            }
        }
        Dispatcher {
            routes: routes.into(),
            fallback: self.plugins.fallback.clone(),
            #[cfg(feature = "axum")]
            own: own::Own::of(self),
        }
    }
}

impl Dispatcher {
    /// Serves `request` (its `method`, `path`, `query`, headers and body)
    /// as the adapters do: a 404 for a path no route serves, a 405 for a
    /// method its routes do not answer.
    pub async fn dispatch(&self, state: &AppState, request: Request) -> Answer {
        let head = request.method.eq_ignore_ascii_case("HEAD");
        #[cfg(feature = "axum")]
        if let Some(own) = &self.own {
            let method = if head { "GET" } else { &request.method };
            if self.template(method, &request.path).is_none() {
                return own.serve(state, request).await;
            }
        }
        let answer = self.dispatched(state, request).await;
        match head {
            true => without_body(answer),
            false => answer,
        }
    }

    /// [`dispatch`](Dispatcher::dispatch) before a `HEAD`'s body is
    /// dropped.
    async fn dispatched(&self, state: &AppState, mut request: Request) -> Answer {
        let slashed = ends_with_slash(&request.path);
        let path: Vec<&str> = request.path.split('/').filter(|p| !p.is_empty()).collect();
        let found: Vec<(&Entry, Matched)> = self
            .routes
            .iter()
            .filter_map(|entry| Some((entry, entry.matches(&path, slashed)?)))
            .collect();
        if found.is_empty() {
            if let Some(refused) = too_large(state, &request, call::body_limit()) {
                return refused;
            }
            return match &self.fallback {
                Some(fallback) => {
                    let rest = Some(request.path.clone());
                    fallback(RouteCall {
                        state: state.clone(),
                        request,
                        rest,
                    })
                    .await
                }
                None => Answer::new(404),
            };
        }
        // A `HEAD` is answered by the `GET` route, as axum does.
        let method = match request.method.to_ascii_uppercase().as_str() {
            "HEAD" => "GET".to_owned(),
            other => other.to_owned(),
        };
        let best = found
            .into_iter()
            .filter(|(entry, _)| entry.method.upper() == method)
            .min_by(|(_, a), (_, b)| a.rank.cmp(&b.rank));
        let Some((entry, matched)) = best else {
            return Answer::new(405);
        };
        // What the adapters refuse before reading the body: past the
        // route's limit.
        let limit = match &entry.target {
            Target::Route(route) => route.limit(),
            Target::Served(served, operation) => call::limit_of(served.as_ref(), operation),
        };
        if let Some(refused) = too_large(state, &request, limit) {
            return refused;
        }
        match &entry.target {
            Target::Route(route) => {
                (route.handler)(RouteCall {
                    state: state.clone(),
                    request,
                    rest: matched.rest,
                })
                .await
            }
            Target::Served(served, operation) => {
                let object = served.kind() == Kind::Resource;
                let (mut id, mut segments) = (None, Vec::new());
                for (name, value) in matched.captured {
                    match name == "id" && object {
                        true => id = Some(value),
                        false => segments.push((name, value)),
                    }
                }
                request.segments = Segments::new(segments);
                call::handle(state, served.clone(), *operation, id, request).await
            }
        }
    }

    /// Whether it serves the application's own routes (`.axum(..)`), which
    /// [`template`](Dispatcher::template) does not know.
    #[doc(hidden)]
    pub fn serves_own(&self) -> bool {
        #[cfg(feature = "axum")]
        return self.own.is_some();
        #[cfg(not(feature = "axum"))]
        false
    }

    /// The route `method` and `path` reach, as the document writes it
    /// (`/stations/{id}`): what the tests' client checks an answer
    /// against. `None` when no route serves them.
    pub fn template(&self, method: &str, path: &str) -> Option<String> {
        let slashed = ends_with_slash(path);
        let path: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let method = method.to_ascii_uppercase();
        let (entry, _) = self
            .routes
            .iter()
            .filter(|entry| entry.method.upper() == method)
            .filter_map(|entry| Some((entry, entry.matches(&path, slashed)?)))
            .min_by(|(_, a), (_, b)| a.rank.cmp(&b.rank))?;
        let mut url = String::new();
        for part in &entry.parts {
            url.push('/');
            match part {
                Part::Literal(literal) => url.push_str(literal),
                Part::Segment(name) => {
                    url.push('{');
                    url.push_str(name);
                    url.push('}');
                }
            }
        }
        if entry.tail {
            url.push_str("/{rest}");
        } else if entry.slash {
            url.push('/');
        }
        Some(match url.is_empty() {
            true => "/".to_owned(),
            false => url,
        })
    }
}

/// The `413` of a body past `limit`, in the request's language.
fn too_large(state: &AppState, request: &Request, limit: usize) -> Option<Answer> {
    if request.body.len() <= limit {
        return None;
    }
    let lang = crate::langs::Chosen::of_request(&state.services, request);
    Some(call::too_large_in(&lang))
}

/// A `HEAD`'s answer as a server sends it: the `GET`'s status and
/// headers, its body's length in `Content-Length`, no body.
fn without_body(mut answer: Answer) -> Answer {
    if answer.stream.take().is_none() && !answer.headers.iter().any(|(n, _)| n == "content-length")
    {
        let length = answer.body.len().to_string();
        answer.set_header("content-length", &length);
    }
    answer.body.clear();
    answer
}
