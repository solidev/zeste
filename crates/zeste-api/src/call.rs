//! One call of a resource, as zeste sees it, between the web framework and
//! the pipeline.
//!
//! The adapters turn a request into a [`Request`] and give it to
//! [`handle`], which authenticates it, runs the [`Around`] hooks the
//! plugins gave, serves it, and returns an [`Answer`] the adapter writes
//! back. All of it is written once, here, for both frameworks: a hook is
//! not compiled again per resource, nor per framework.
//!
//! Each call is a `tracing` span (`request`, at `info`), whose end is
//! logged with its status and duration.

mod answer;
mod limits;
mod streamed;
#[cfg(test)]
mod tests;

pub use answer::Answer;
pub(crate) use limits::saturated;
pub use limits::{Reading, body_limit, limit_of, reading_of, too_large, too_large_in};
pub use streamed::{BodyStream, Bytes, Pieces, Read, Stream};

use crate::params::RawParams as _;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use serde_json::Value;
use tracing::Instrument;

use crate::auth::{AppState, BoxFuture, Ctx, Identity, Incoming, POSITION_HEADER};
use crate::error::ApiError;
use crate::params::QueryParams;
use crate::resource::{self, Method};
use crate::serve::{Kind, Served};
use crate::view::Segments;

/// A request, as an adapter reads it.
#[derive(Debug, Clone, Default)]
pub struct Request {
    /// `GET`, `POST`…
    pub method: String,
    /// The path, as the client sent it (`/network/stations/42`).
    pub path: String,
    /// The query string, without its `?`.
    pub query: String,
    /// Every header, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The client's address, as the server sees it (a proxy's, behind one).
    pub peer: Option<SocketAddr>,
    /// The body, as it was sent.
    pub body: Vec<u8>,
    /// The body as it comes, unread, for an action that reads it so
    /// ([`Uploads`](crate::uploads::Uploads)): `body` is then empty. Set
    /// by the adapters; `None` from the tests' client, whose `body` is
    /// read the same way.
    pub incoming: Option<BodyStream>,
    /// The segments of the path its route names (`{line}`), decoded; the
    /// `{id}` of a resource's object is [`Call::id`].
    pub segments: Segments,
}

impl Request {
    /// The first value of a header (`name` in lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The client's address: the peer's, or, from one of the `trusted`
    /// proxies, the last entry of `X-Forwarded-For` that is not itself a
    /// trusted proxy.
    ///
    /// Each proxy appends the address it received from: the entries on
    /// the right were written by trusted proxies, those on the left by
    /// whoever sent the request, so the first entry can be forged by the
    /// client.
    ///
    /// An IPv4 address is given as one, also when the server listens on
    /// `[::]` and has it in IPv6 (`::ffff:192.0.2.7`).
    pub fn client_address(&self, trusted: &[crate::Proxy]) -> Option<std::net::IpAddr> {
        let peer = self.peer.map(|p| p.ip())?;
        if !crate::proxy::trusts(trusted, &peer) {
            return Some(peer.to_canonical());
        }
        // Several headers are one list, in their order.
        let forwarded: Vec<&str> = self
            .headers
            .iter()
            .filter(|(name, _)| name == "x-forwarded-for")
            .flat_map(|(_, value)| value.split(','))
            .collect();
        let mut address = peer;
        for entry in forwarded.into_iter().rev() {
            let Ok(ip) = entry.trim().parse::<std::net::IpAddr>() else {
                break;
            };
            address = ip;
            if !crate::proxy::trusts(trusted, &ip) {
                break;
            }
        }
        Some(address.to_canonical())
    }
}

/// What a call asks of a resource, or of a view (an action).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// A list of the resource's objects (`GET /stations`).
    List,
    /// One object, by its key (`GET /stations/42`).
    Retrieve,
    /// A creation (`POST /stations`).
    Create,
    /// PUT, or PATCH when `partial`.
    Update {
        /// A PATCH: only the fields the body sends.
        partial: bool,
    },
    /// A deletion (`DELETE /stations/42`).
    Destroy,
    /// A business action: a GET does not change anything.
    Action {
        /// Its name: the function's.
        name: &'static str,
        /// Its HTTP method.
        method: Method,
        /// A GET whose answers may be kept, as a list's
        /// ([`Action::cached`](crate::Action::cached)).
        cached: bool,
        /// The tables such an answer reads besides its host's
        /// ([`Action::reads`](crate::Action::reads)).
        reads: &'static [&'static str],
        /// The status of its answer ([`Action::status`](crate::Action::status)).
        status: u16,
        /// Its own throttling ([`Action::throttle`](crate::Action::throttle)):
        /// its host's when it says none.
        throttle: Option<crate::throttle::Declared>,
        /// What it reads and answers besides JSON ([`Action::transfer`](crate::Action::transfer)):
        /// its body's limit.
        transfer: crate::Transfer,
    },
}

impl Operation {
    /// The name the permission rules use (`list`, `partial_update`, an
    /// action's name).
    pub fn name(&self) -> &'static str {
        match self {
            Operation::List => "list",
            Operation::Retrieve => "retrieve",
            Operation::Create => "create",
            Operation::Update { partial: false } => "update",
            Operation::Update { partial: true } => "partial_update",
            Operation::Destroy => "destroy",
            Operation::Action { name, .. } => name,
        }
    }

    /// May it change something?
    pub fn writes(&self) -> bool {
        match self {
            Operation::List | Operation::Retrieve => false,
            Operation::Action { method, .. } => *method != Method::Get,
            _ => true,
        }
    }

    /// Is it a read of the resource's objects: a list or a retrieve?
    pub fn reads_objects(&self) -> bool {
        matches!(self, Operation::List | Operation::Retrieve)
    }

    /// May its answer be kept and sent again (the cache, `ETags`)? A list,
    /// a retrieve, and a GET action that says `cached`.
    pub fn may_be_kept(&self) -> bool {
        match self {
            Operation::List | Operation::Retrieve => true,
            Operation::Action {
                method: Method::Get,
                cached,
                ..
            } => *cached,
            _ => false,
        }
    }
}

/// A call of a resource or a view, as the hooks see it: [`Call::path`]
/// names the resource or the view, [`Call::kind`] says which, the
/// operation's name is the action's.
pub struct Call<'a> {
    /// The application's state.
    pub state: &'a AppState,
    /// The resource or the view called.
    pub served: &'a dyn Served,
    /// What is asked of it.
    pub operation: Operation,
    /// The object of a retrieve, an update, a deletion, a detail action.
    pub id: Option<&'a str>,
    /// The query string, read.
    pub params: &'a QueryParams,
    /// The request, as the adapter read it.
    pub request: &'a Request,
    /// The context the call is served in, or why it cannot be (wrong
    /// credentials).
    pub ctx: &'a Result<Ctx, ApiError>,
    /// What the throttle said of it, when it is throttled: refused, it is
    /// answered `429` where the resource would be called, inside the
    /// hooks (the audit log and the metrics see it, a cache does not
    /// answer it).
    pub throttle: Option<crate::throttle::Verdict>,
}

impl Call<'_> {
    /// The resource's path (`network/stations`), the same for every
    /// object; a view's (`dashboard`).
    pub fn path(&self) -> &'static str {
        self.served.path()
    }

    /// A resource, a view or an endpoint.
    pub fn kind(&self) -> Kind {
        self.served.kind()
    }

    /// The tables its answer is read from: a list's or a retrieve's
    /// selected fields', or, for an action, its host's and those it
    /// names (`cached(Line)`). `None` when they cannot be told: an answer
    /// a cache must not keep.
    pub fn tables(&self) -> Option<Vec<&'static str>> {
        match self.operation {
            Operation::List | Operation::Retrieve => {
                self.served.tables_for(self.ctx()?, self.params)
            }
            Operation::Action { reads, .. } => {
                let mut tables = self.served.tables();
                tables.extend(reads);
                tables.sort_unstable();
                tables.dedup();
                Some(tables)
            }
            _ => Some(self.served.tables()),
        }
    }

    /// The user who calls, when the request is signed in.
    pub fn user(&self) -> Option<&Identity> {
        self.ctx.as_ref().ok()?.user.as_ref()
    }

    /// Refused by the throttle: answered `429` in place of the resource.
    /// A hook that answers without calling the resource (a cache) lets
    /// such a call through.
    pub fn throttled(&self) -> bool {
        self.throttle.is_some_and(|verdict| verdict.refused())
    }

    /// The format a list or a retrieve is exported in, when the request
    /// asks for one the application has (`?format=`, `Accept`): an answer
    /// that is not JSON, which a hook that keeps answers leaves alone.
    pub fn export_format(&self) -> Option<std::sync::Arc<dyn crate::export::Format>> {
        if !self.operation.reads_objects() {
            return None;
        }
        let crate::export::Formats(formats) = self.ctx()?.service::<crate::export::Formats>()?;
        if formats.is_empty() {
            return None;
        }
        crate::export::Formats(formats.clone())
            .chosen(self.params.value("format"), self.request.header("accept"))
    }

    /// Does a list or a retrieve ask, with `?format=`, for a format the
    /// application does not have? `json` is always known. DRF answers it
    /// 404, and so does zeste.
    pub fn unknown_format(&self) -> bool {
        let Some(name) = self.params.value("format") else {
            return false;
        };
        if !self.operation.reads_objects() || name == "json" {
            return false;
        }
        let known = self
            .ctx()
            .and_then(|ctx| ctx.service::<crate::export::Formats>())
            .is_some_and(|crate::export::Formats(formats)| {
                formats.iter().any(|f| f.name() == name)
            });
        !known
    }

    /// The context the call is served in; `None` when it cannot be (wrong
    /// credentials: the call is answered 401).
    pub fn ctx(&self) -> Option<&Ctx> {
        self.ctx.as_ref().ok()
    }

    /// The first value of a header of the request (`name` in lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.request.header(name)
    }

    /// The parents of a nested route (`/trains/{train}/wagons`): each by
    /// its segment and its key as the URL has it (`[("train", "3")]`),
    /// the outermost first. Empty on a resource's own routes, a view's.
    #[cfg(feature = "nested-routes")]
    pub fn parents(&self) -> Vec<(&'static str, &str)> {
        let Some(info) = self.served.nesting() else {
            return Vec::new();
        };
        info.parents
            .iter()
            .filter_map(|level| Some((level.segment, self.request.segments.get(level.segment)?)))
            .collect()
    }

    /// The nested form this call is of (`train`), if any.
    #[cfg(feature = "nested-routes")]
    pub fn form(&self) -> Option<&'static str> {
        self.served.nesting().map(|info| info.name)
    }

    /// An option of the resource (`#[resource(options(...))]`).
    pub fn option(&self, name: &str) -> Option<resource::OptionValue> {
        resource::option(self.served.options(), name)
    }
}

/// A hook around every resource call: it can look at the call, answer it
/// without calling the resource (a cached answer), change the answer (a
/// header), or time it.
pub trait Around: Send + Sync + 'static {
    /// Answers `call`: by `next.run(call)` (the other hooks, then the
    /// resource), with or without changing its answer, or without it.
    fn around<'a>(&'a self, call: &'a Call<'a>, next: Next<'a>) -> BoxFuture<'a, Answer>;
}

/// The rest of the hooks, then the resource.
pub struct Next<'a> {
    hooks: &'a [Arc<dyn Around>],
}

impl<'a> Next<'a> {
    /// Runs the next hook, or, after the last, the resource or the view.
    pub fn run(self, call: &'a Call<'a>) -> BoxFuture<'a, Answer> {
        match self.hooks.split_first() {
            Some((hook, rest)) => hook.around(call, Next { hooks: rest }),
            // A panic in the resource is an answer to the hooks, as any
            // other 500: a metric counts it, a cache does not keep it.
            None => Box::pin(guarded("serving a resource", serve(call))),
        }
    }
}

/// `future`, whose panic is a 500: logged, and answered as any other
/// error of the server. The web frameworks answer nothing to a request
/// whose handler panics: they close its connection.
///
/// What the panic left half done is what an error would have left: a
/// transaction it was in is rolled back when it is dropped.
pub async fn guarded<F>(doing: &'static str, future: F) -> Answer
where
    F: Future<Output = Answer>,
{
    match Caught(Box::pin(future)).await {
        Ok(answer) => answer,
        Err(panic) => panicked(doing, panic.as_ref()),
    }
}

/// The 500 of a panic, its message logged with what was being done.
pub(crate) fn panicked(doing: &str, panic: &(dyn std::any::Any + Send)) -> Answer {
    let said = panic
        .downcast_ref::<&str>()
        .map(|said| (*said).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_owned());
    Answer::error(&ApiError::Internal(format!("panic while {doing}: {said}")))
}

/// A future polled where a panic is caught.
pub(crate) struct Caught<F>(pub(crate) std::pin::Pin<Box<F>>);

impl<F: Future> Future for Caught<F> {
    type Output = std::thread::Result<F::Output>;

    fn poll(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        use std::task::Poll;
        // Unwind safe: after a panic the future is dropped, never polled
        // again; what it shared is behind locks that do not stay poisoned.
        let polled =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.0.as_mut().poll(cx)));
        match polled {
            Ok(Poll::Pending) => Poll::Pending,
            Ok(Poll::Ready(output)) => Poll::Ready(Ok(output)),
            Err(panic) => Poll::Ready(Err(panic)),
        }
    }
}

/// Serves one request of a resource or a view: what both adapters call.
pub async fn handle(
    state: &AppState,
    served: Arc<dyn Served>,
    operation: Operation,
    id: Option<String>,
    request: Request,
) -> Answer {
    let span = tracing::info_span!(
        target: "zeste::request",
        "request",
        method = %request.method,
        resource = served.path(),
        operation = operation.name(),
        id = id.as_deref(),
        user = tracing::field::Empty,
    );
    // The resource's own panic is caught further in; this one is for the
    // hooks around it and for what is here.
    guarded("answering a request", async move {
        let started = Instant::now();
        let params = QueryParams::parse(&request.query);
        // A browser whose access cookie has expired: renewed.
        let (request, owed) = crate::session::renewed(state, request).await;
        // The `Authorization` header, else the session's cookie (whose
        // request that may change something must come from the site).
        let (authorization, by_cookie) = crate::session::credentials(&state.services, &request);
        let ctx = match crate::session::check_origin(&state.services, &request, by_cookie) {
            Ok(()) => {
                state
                    .enter(Incoming {
                        authorization: authorization.as_deref(),
                        writes: operation.writes(),
                        position: request.header(POSITION_HEADER),
                        target: Some(crate::scope::Target::of(&request)),
                    })
                    .await
            }
            Err(refused) => Err(refused),
        };
        // Its languages: `?lang=`, the user's, `Accept-Language`.
        #[cfg(feature = "i18n")]
        let ctx = ctx
            .map(|ctx| crate::langs::of_request(ctx, &request, params.value(crate::langs::PARAM)));
        if let Ok(Ctx {
            user: Some(user), ..
        }) = &ctx
        {
            tracing::Span::current().record("user", tracing::field::display(user.id));
        }
        // Counted before the hooks, a cache's included: a kept answer is
        // a request as any other.
        let throttle = counted(state, served.as_ref(), &operation, &ctx, &request).await;
        let call = Call {
            state,
            served: served.as_ref(),
            operation,
            id: id.as_deref(),
            params: &params,
            request: &request,
            ctx: &ctx,
            throttle: throttle.map(|(verdict, _)| verdict),
        };
        let mut answer = Next {
            hooks: &state.around,
        }
        .run(&call)
        .await;
        if let Some((verdict, true)) = throttle {
            verdict.headers(&mut answer);
        }
        #[cfg(feature = "i18n")]
        if let Ok(ctx) = &ctx {
            crate::langs::content_language(ctx, &mut answer);
        }
        owed.set_on(&mut answer);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        tracing::info!(target: "zeste::request", status = answer.status, ms, "answered");
        answer
    })
    .instrument(span)
    .await
}

/// The request counted by the application's throttle, when it is on: its
/// verdict, and whether the answer says the `RateLimit-*` headers.
async fn counted(
    state: &AppState,
    served: &dyn Served,
    operation: &Operation,
    ctx: &Result<Ctx, ApiError>,
    request: &Request,
) -> Option<(crate::throttle::Verdict, bool)> {
    let throttling = state.services.get::<crate::throttle::Throttling>()?;
    if !throttling.is_on() {
        return None;
    }
    let user = ctx.as_ref().ok().and_then(|ctx| ctx.user.as_ref());
    throttling
        .check(
            served,
            operation,
            user.map(|user| user.id),
            state.client_address(request),
        )
        .await
        .map(|verdict| (verdict, throttling.rate_limit_headers()))
}

/// The body of a request: JSON, a form with files when the storage
/// reads it ([`crate::files`]), or a form without files (urlencoded, as
/// DRF's `FormParser` reads one).
pub fn body(request: &Request) -> Result<Value, ApiError> {
    let content_type = request.header("content-type").unwrap_or_default();
    if content_type.starts_with(MULTIPART) {
        return crate::files::multipart(content_type, &request.body);
    }
    if content_type.starts_with(URLENCODED) {
        return Ok(crate::form_body::urlencoded(&request.body));
    }
    resource::json_body(&request.body)
}

/// A form with files.
const MULTIPART: &str = "multipart/form-data";
/// A form without files.
const URLENCODED: &str = "application/x-www-form-urlencoded";

/// Is the request's body a form (its values texts, read as their
/// fields' types)?
fn is_form(request: &Request) -> bool {
    request
        .header("content-type")
        .is_some_and(|t| t.starts_with(MULTIPART) || t.starts_with(URLENCODED))
}

/// The innermost step: the resource itself.
async fn serve(call: &Call<'_>) -> Answer {
    let lang = crate::langs::Chosen::of_call(call);
    if let Some(verdict) = call.throttle
        && verdict.refused()
    {
        return verdict.answer_in(&lang);
    }
    let ctx = match call.ctx {
        Ok(ctx) => ctx,
        Err(e) => return Answer::error_in(e, &lang),
    };
    match served(call, ctx).await {
        Ok(mut answer) => {
            if call.operation.writes()
                && let Some(position) = call.state.written(ctx).await
            {
                answer.set_header(POSITION_HEADER, position.to_string());
            }
            answer
        }
        Err(e) => Answer::error_in(&e, ctx),
    }
}

async fn served(call: &Call<'_>, ctx: &Ctx) -> Result<Answer, ApiError> {
    let (served, params) = (call.served, call.params);
    let form;
    let ctx = match is_form(call.request) {
        true => {
            form = Ctx {
                form: true,
                ..ctx.clone()
            };
            &form
        }
        false => ctx,
    };
    let id = || call.id.ok_or(ApiError::NotFound);
    if call.unknown_format() {
        return Err(ApiError::NotFound);
    }
    // A nested form: each parent seen first, then the resource restricted
    // to the last one.
    #[cfg(feature = "nested-routes")]
    let within;
    #[cfg(feature = "nested-routes")]
    let ctx = match served
        .within(ctx, &call.request.segments, call.operation.name())
        .await?
    {
        Some(nested) => {
            within = nested;
            &within
        }
        None => ctx,
    };
    // A list or an object in another format than JSON: an export.
    if let Some(format) = call.export_format() {
        let id = match call.operation {
            Operation::Retrieve => Some(id()?),
            _ => None,
        };
        return served.export(ctx, id, params, format).await;
    }
    run(call, ctx).await
}

/// The operation itself, on the resource or the view: its answer, in
/// JSON.
async fn run(call: &Call<'_>, ctx: &Ctx) -> Result<Answer, ApiError> {
    let (served, params) = (call.served, call.params);
    let id = || call.id.ok_or(ApiError::NotFound);
    Ok(match call.operation {
        Operation::List => Answer::json(200, served.list(ctx, params).await?),
        Operation::Retrieve => Answer::json(200, served.retrieve(ctx, id()?, params).await?),
        Operation::Create => {
            let body = body(call.request)?;
            Answer::json(201, served.create(ctx, params, &body).await?)
        }
        Operation::Update { partial } => {
            let body = body(call.request)?;
            Answer::json(
                200,
                served.update(ctx, id()?, params, &body, partial).await?,
            )
        }
        Operation::Destroy => match served.destroy(ctx, id()?, params).await? {
            Some(body) => Answer::value(200, &body),
            None => Answer::new(204),
        },
        Operation::Action {
            name,
            status,
            transfer,
            ..
        } => {
            // What an `sse` action resumes from, when it asks
            // (`LastEventId`).
            ctx.keep_last_event_id(call.request.header("last-event-id"));
            // A body read as it comes is the action's to read, after its
            // rules and its object: kept for it, unread.
            let body = match transfer.uploads {
                Some(_) => {
                    let limit = limit_of(call.served, &call.operation);
                    ctx.keep_body(crate::uploads::sent(call.request, limit));
                    Value::Null
                }
                None => body(call.request)?,
            };
            let out = served
                .action(
                    ctx,
                    name,
                    call.id,
                    params.clone(),
                    body,
                    call.request.segments.clone(),
                )
                .await?;
            // What it kept (an `sse` action's stream, a file), else its JSON.
            crate::kept::answer(ctx, call.request, status, &out).await?
        }
    })
}
