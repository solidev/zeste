//! Mounting a resource or a view in axum.
//!
//! The routes are written once, against [`Served`]: nothing here is compiled
//! again for each resource. Each route reads the request into a
//! [`Request`] and hands it to [`call::handle`], shared with actix-web.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, RawPathParams, State};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, delete, get, patch, post, put};

use crate::auth::AppState;
use crate::call::{self, Answer, Operation, Request};
use crate::error::ApiError;
use crate::plugin::{Route, RouteCall};
use crate::resource::{Method, Writes};
use crate::serve::{Kind, Serve, Served};
use crate::slash::TrailingSlash;
use crate::view::{Segments, ServeView, View};

/// The routes of `R`, without trailing slash, as the current API:
/// `GET` and `POST /<path>`, `GET`, `PUT`, `PATCH` and `DELETE /<path>/{id}`,
/// and one route per action. The router's
/// state is the [`AppState`]:
/// `Router::new().merge(router::<R>()).with_state(state)`.
pub fn router<R: Writes>() -> Router<AppState> {
    serve(Arc::new(Serve::<R>::default()), TrailingSlash::Never)
}

/// The routes of the view `V`: one per action, the methods of one path
/// together.
pub fn view_router<V: View>() -> Router<AppState> {
    serve(Arc::new(ServeView::<V>::default()), TrailingSlash::Never)
}

type Resource = Arc<dyn Served>;

/// The segments a route names, as the request has them: the `{id}` of a
/// resource's object apart.
type Captured = Result<RawPathParams, axum::extract::rejection::RawPathParamsRejection>;

fn on(resource: &Resource, operation: Operation) -> MethodRouter<AppState> {
    let resource = resource.clone();
    let object = resource.kind() == Kind::Resource;
    let handler = move |State(state): State<AppState>,
                        captured: Captured,
                        request: axum::extract::Request| {
        let resource = resource.clone();
        async move {
            let (mut id, mut segments) = (None, Vec::new());
            if let Ok(captured) = &captured {
                for (name, value) in captured {
                    match name == "id" && object {
                        true => id = Some(value.to_owned()),
                        false => segments.push((name.to_owned(), value.to_owned())),
                    }
                }
            }
            answer(
                resource,
                operation,
                state,
                id,
                Segments::new(segments),
                request,
            )
            .await
        }
    };
    method_router(operation, handler)
}

fn by_method<H, T>(method: Method, handler: H) -> MethodRouter<AppState>
where
    H: axum::handler::Handler<T, AppState>,
    T: 'static,
{
    match method {
        Method::Get => get(handler),
        Method::Post => post(handler),
        Method::Put => put(handler),
        Method::Patch => patch(handler),
        Method::Delete => delete(handler),
    }
}

fn method_router<H, T>(operation: Operation, handler: H) -> MethodRouter<AppState>
where
    H: axum::handler::Handler<T, AppState>,
    T: 'static,
{
    match operation {
        Operation::List | Operation::Retrieve => get(handler),
        Operation::Create => post(handler),
        Operation::Update { partial: false } => put(handler),
        Operation::Update { partial: true } => patch(handler),
        Operation::Destroy => delete(handler),
        Operation::Action { method, .. } => by_method(method, handler),
    }
}

/// The routes of a resource or a view given as [`Served`], in the form
/// `slash` says: a resource's list and objects, and every action's, the
/// methods of one path together (a view's `GET` and `POST /dashboard`).
pub fn serve(resource: Resource, slash: TrailingSlash) -> Router<AppState> {
    let mut routes: Vec<(String, MethodRouter<AppState>)> = Vec::new();
    for route in crate::serve::routes(resource.as_ref(), slash) {
        let methods = on(&resource, route.operation);
        match routes.iter_mut().find(|(at, _)| *at == route.url) {
            Some((_, merged)) => *merged = std::mem::take(merged).merge(methods),
            None => routes.push((route.url, methods)),
        }
    }
    routes
        .into_iter()
        .fold(Router::new(), |router, (url, methods)| {
            router.route(&url, methods)
        })
}

/// A route of a plugin.
/// The application's fallback ([`Setup::fallback`](crate::Setup::fallback)):
/// a handler of any request no route serves, its path as `rest`.
pub(crate) fn fallback(
    handler: crate::plugin::RouteFn,
) -> impl Fn(State<AppState>, axum::extract::Request) -> crate::auth::BoxFuture<'static, Response>
+ Clone
+ Send
+ Sync
+ 'static {
    move |State(state): State<AppState>, request: axum::extract::Request| {
        let handler = handler.clone();
        Box::pin(async move {
            match read(&state, request, call::Reading::Whole(call::body_limit())).await {
                Ok(request) => {
                    let rest = Some(request.path.clone());
                    respond(
                        handler(RouteCall {
                            state,
                            request,
                            rest,
                        })
                        .await,
                    )
                }
                Err(answer) => respond(answer),
            }
        })
    }
}

pub(crate) fn route(route: Route) -> Router<AppState> {
    let handler = route.handler.clone();
    let limit = call::Reading::Whole(route.limit());
    let method = |r: MethodRouter<AppState>| r;
    match route.prefix() {
        Some(prefix) => {
            let h = move |State(state): State<AppState>,
                          Path(rest): Path<String>,
                          request: axum::extract::Request| {
                let handler = handler.clone();
                async move {
                    match read(&state, request, limit).await {
                        Ok(request) => respond(
                            handler(RouteCall {
                                state,
                                request,
                                rest: Some(rest),
                            })
                            .await,
                        ),
                        Err(answer) => respond(answer),
                    }
                }
            };
            let r = by_method(route.method, h);
            Router::new().route(&format!("{prefix}/{{*rest}}"), method(r))
        }
        None => {
            let h = move |State(state): State<AppState>, request: axum::extract::Request| {
                let handler = handler.clone();
                async move {
                    match read(&state, request, limit).await {
                        Ok(request) => respond(
                            handler(RouteCall {
                                state,
                                request,
                                rest: None,
                            })
                            .await,
                        ),
                        Err(answer) => respond(answer),
                    }
                }
            };
            let r = by_method(route.method, h);
            Router::new().route(&route.path, method(r))
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        respond(Answer::error(&self))
    }
}

async fn answer(
    resource: Resource,
    operation: Operation,
    state: AppState,
    id: Option<String>,
    segments: Segments,
    request: axum::extract::Request,
) -> Response {
    let reading = call::reading_of(resource.as_ref(), &operation);
    match read(&state, request, reading).await {
        Ok(mut request) => {
            request.segments = segments;
            respond(call::handle(&state, resource, operation, id, request).await)
        }
        Err(answer) => respond(answer),
    }
}

/// The request as zeste reads it, its body as `reading` says: whole, up
/// to its limit, or left to the action as it comes.
async fn read(
    state: &AppState,
    request: axum::extract::Request,
    reading: call::Reading,
) -> Result<Request, Answer> {
    let (parts, body) = request.into_parts();
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0);
    let request = Request {
        method: parts.method.as_str().to_owned(),
        path: parts.uri.path().to_owned(),
        query: parts.uri.query().unwrap_or("").to_owned(),
        headers: parts
            .headers
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    value.to_str().unwrap_or("").to_owned(),
                )
            })
            .collect(),
        peer,
        body: Vec::new(),
        incoming: None,
        segments: Segments::default(),
    };
    let limit = match reading {
        call::Reading::Whole(limit) => limit,
        call::Reading::Streamed => {
            use futures_util::TryStreamExt as _;
            let pieces = body.into_data_stream().map_err(std::io::Error::other);
            return Ok(Request {
                incoming: Some(crate::call::BodyStream::new(pieces)),
                ..request
            });
        }
    };
    match axum::body::to_bytes(body, limit).await {
        Ok(body) => Ok(Request {
            body: body.to_vec(),
            ..request
        }),
        // Past the limit: refused in the request's language.
        Err(_) => {
            let lang = crate::langs::Chosen::of_request(&state.services, &request);
            Err(call::too_large_in(&lang))
        }
    }
}

pub(crate) fn respond(answer: Answer) -> Response {
    // A streamed body is sent chunked, as its pieces come.
    let body = match answer.stream.as_ref().and_then(|stream| stream.take()) {
        Some(pieces) => Body::from_stream(pieces),
        None => Body::from(answer.body),
    };
    let mut response = Response::new(body);
    *response.status_mut() =
        StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers = response.headers_mut();
    for (name, value) in answer.headers {
        if let (Ok(name), Ok(value)) = (HeaderName::try_from(name), HeaderValue::try_from(value)) {
            headers.append(name, value);
        }
    }
    response
}
