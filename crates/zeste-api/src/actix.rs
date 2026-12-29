//! Mounting a resource or a view in actix-web.
//!
//! The routes are written once, against [`Served`]: nothing here is compiled
//! again for each resource. Each route reads the request into a
//! [`Request`] and hands it to [`call::handle`], shared with axum.

use std::sync::Arc;

use actix_web::http::StatusCode;
use actix_web::{HttpRequest, HttpResponse, ResponseError, Scope, web};

use crate::auth::AppState;
use crate::call::{self, Answer, Operation, Request};
use crate::error::ApiError;
use crate::plugin::{Route, RouteCall};
use crate::resource::{Method, Writes};
use crate::serve::{Kind, Serve, Served};
use crate::slash::TrailingSlash;
use crate::view::Segments;

/// The routes of `R`, without trailing slash, as the current API:
/// `GET` and `POST /<path>`, `GET`, `PUT`, `PATCH` and `DELETE /<path>/{id}`,
/// and one route per action. The
/// application must hold a `web::Data<AppState>`.
pub fn scope<R: Writes>() -> Scope {
    serve(Arc::new(Serve::<R>::default()), TrailingSlash::Never)
}

type Resource = Arc<dyn Served>;

fn by_method(method: Method) -> actix_web::Route {
    match method {
        Method::Get => get_or_head(),
        Method::Post => web::post(),
        Method::Put => web::put(),
        Method::Patch => web::patch(),
        Method::Delete => web::delete(),
    }
}

/// A `GET` route that answers `HEAD` too, as axum's `get` does (actix-web
/// sends a `HEAD`'s answer without its body).
fn get_or_head() -> actix_web::Route {
    use actix_web::guard;
    web::route().guard(guard::Any(guard::Get()).or(guard::Head()))
}

fn method_route(operation: Operation) -> actix_web::Route {
    match operation {
        Operation::List | Operation::Retrieve => get_or_head(),
        Operation::Create => web::post(),
        Operation::Update { partial: false } => web::put(),
        Operation::Update { partial: true } => web::patch(),
        Operation::Destroy => web::delete(),
        Operation::Action { method, .. } => by_method(method),
    }
}

fn on(resource: &Resource, operation: Operation) -> actix_web::Route {
    let resource = resource.clone();
    let object = resource.kind() == Kind::Resource;
    method_route(operation).to(
        move |state: web::Data<AppState>, req: HttpRequest, payload: web::Payload| {
            let resource = resource.clone();
            async move {
                let (mut id, mut segments) = (None, Vec::new());
                for (name, value) in req.match_info().iter() {
                    match name == "id" && object {
                        true => id = Some(value.to_owned()),
                        false => segments.push((name.to_owned(), value.to_owned())),
                    }
                }
                let reading = call::reading_of(resource.as_ref(), &operation);
                match read(&state, &req, payload, reading).await {
                    Ok(mut request) => {
                        request.segments = Segments::new(segments);
                        respond(call::handle(&state, resource, operation, id, request).await)
                    }
                    Err(answer) => respond(answer),
                }
            }
        },
    )
}

/// The routes of a resource given as [`Served`], in the form `slash`
/// says: a scope of its path.
pub fn serve(resource: Resource, slash: TrailingSlash) -> Scope {
    let prefix = format!("/{}", resource.path());
    let mut scope = web::scope(&prefix);
    // Actions first: `/<path>/<action>` must not be read as `/<path>/{id}`.
    let (actions, own): (Vec<_>, Vec<_>) = grouped(&resource, slash)
        .into_iter()
        .partition(|(_, action, _)| *action);
    for (url, _, routes) in actions.into_iter().chain(own) {
        // Within the scope: `` for the list, `/` for it under `Always`.
        let path = &url[prefix.len()..];
        scope = scope.service(
            routes
                .into_iter()
                .fold(web::resource(path), |r, route| r.route(route)),
        );
    }
    scope
}

/// The routes of a resource or a view, by URL: the methods of one path
/// together, as one actix-web resource (a second one at the same path
/// would never be reached: the first answers 405); whether it is an
/// action's.
fn grouped(
    resource: &Resource,
    slash: TrailingSlash,
) -> Vec<(String, bool, Vec<actix_web::Route>)> {
    let mut routes: Vec<(String, bool, Vec<actix_web::Route>)> = Vec::new();
    for route in crate::serve::routes(resource.as_ref(), slash) {
        let action = matches!(route.operation, Operation::Action { .. });
        let method = on(resource, route.operation);
        match routes.iter_mut().find(|(at, _, _)| *at == route.url) {
            Some((_, _, methods)) => methods.push(method),
            None => routes.push((route.url, action, vec![method])),
        }
    }
    routes
}

/// The routes of a view given as [`Served`]: each at its whole path, not
/// in a scope, so that a view under a resource's path
/// (`/distances/actions`) is not taken for one of its objects. Mounted
/// before the resources ([`Application::configure`](crate::Application::configure)).
pub fn serve_view(cfg: &mut web::ServiceConfig, view: Resource, slash: TrailingSlash) {
    for (url, _, routes) in grouped(&view, slash) {
        cfg.service(
            routes
                .into_iter()
                .fold(web::resource(url), |r, route| r.route(route)),
        );
    }
}

/// A route of a plugin.
/// The application's fallback ([`Setup::fallback`](crate::Setup::fallback)):
/// the default service, for any request no route serves.
pub(crate) fn fallback(cfg: &mut web::ServiceConfig, handler: crate::plugin::RouteFn) {
    cfg.default_service(web::to(
        move |state: web::Data<AppState>, req: HttpRequest, payload: web::Payload| {
            let handler = handler.clone();
            async move {
                match read(
                    &state,
                    &req,
                    payload,
                    call::Reading::Whole(call::body_limit()),
                )
                .await
                {
                    Ok(request) => {
                        let rest = Some(request.path.clone());
                        respond(
                            handler(RouteCall {
                                state: state.get_ref().clone(),
                                request,
                                rest,
                            })
                            .await,
                        )
                    }
                    Err(answer) => respond(answer),
                }
            }
        },
    ));
}

pub(crate) fn route(cfg: &mut web::ServiceConfig, route: Route) {
    let path = match route.prefix() {
        Some(prefix) => format!("{prefix}/{{rest:.*}}"),
        None => route.path.clone(),
    };
    let method = by_method(route.method);
    let handler = route.handler.clone();
    let limit = call::Reading::Whole(route.limit());
    cfg.route(
        &path,
        method.to(
            move |state: web::Data<AppState>, req: HttpRequest, payload: web::Payload| {
                let handler = handler.clone();
                async move {
                    let rest = req.match_info().get("rest").map(str::to_owned);
                    match read(&state, &req, payload, limit).await {
                        Ok(request) => respond(
                            handler(RouteCall {
                                state: state.get_ref().clone(),
                                request,
                                rest,
                            })
                            .await,
                        ),
                        Err(answer) => respond(answer),
                    }
                }
            },
        ),
    );
}

impl ResponseError for ApiError {
    fn status_code(&self) -> StatusCode {
        StatusCode::from_u16(self.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
    }

    fn error_response(&self) -> HttpResponse {
        respond(Answer::error(self))
    }
}

/// The request as zeste reads it, its body as `reading` says: whole, up
/// to its limit, or left to the action as it comes.
async fn read(
    state: &AppState,
    req: &HttpRequest,
    payload: web::Payload,
    reading: call::Reading,
) -> Result<Request, Answer> {
    let mut request = Request {
        method: req.method().as_str().to_owned(),
        path: req.path().to_owned(),
        query: req.query_string().to_owned(),
        headers: req
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    value.to_str().unwrap_or("").to_owned(),
                )
            })
            .collect(),
        peer: req.peer_addr(),
        body: Vec::new(),
        incoming: None,
        segments: Segments::default(),
    };
    let limit = match reading {
        call::Reading::Whole(limit) => limit,
        call::Reading::Streamed => {
            request.incoming = Some(handed_over(payload));
            return Ok(request);
        }
    };
    let read = payload.to_bytes_limited(limit).await;
    let lang = || crate::langs::Chosen::of_request(&state.services, &request);
    match read {
        Ok(Ok(body)) => request.body = body.to_vec(),
        Ok(Err(_)) => {
            let unreadable = ApiError::BadRequest(crate::Msg::UnreadableBody.into());
            return Err(Answer::error_in(&unreadable, &lang()));
        }
        // Past the limit: refused in the request's language.
        Err(_) => return Err(call::too_large_in(&lang())),
    }
    Ok(request)
}

/// actix-web's body, which stays on its thread, read there and handed over
/// piece by piece to the action's (a few pieces ahead at most: the client
/// waits for the action to read).
fn handed_over(mut payload: web::Payload) -> crate::call::BodyStream {
    use futures_util::StreamExt as _;
    let (sender, receiver) = tokio::sync::mpsc::channel(4);
    actix_web::rt::spawn(async move {
        while let Some(piece) = payload.next().await {
            let piece = piece.map_err(std::io::Error::other);
            if sender.send(piece).await.is_err() {
                break;
            }
        }
    });
    let pieces = futures_util::stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|piece| (piece, receiver))
    });
    crate::call::BodyStream::new(pieces)
}

pub(crate) fn respond(answer: Answer) -> HttpResponse {
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut response = HttpResponse::build(status);
    let pieces = answer.stream.as_ref().and_then(|stream| stream.take());
    for (name, value) in answer.headers {
        // A streamed body of a known length (a file): sent as is, not
        // chunked; actix-web writes the length.
        if pieces.is_some()
            && name == "content-length"
            && let Ok(length) = value.parse::<u64>()
        {
            response.no_chunking(length);
            continue;
        }
        response.append_header((name, value));
    }
    // A streamed body is sent chunked, as its pieces come.
    match pieces {
        Some(pieces) => response.streaming(pieces),
        None => response.body(answer.body),
    }
}
