//! An action of a resource or a view (`#[action]`): its HTTP [`Method`],
//! what it is given ([`ActionInput`]), what the `#[actions]` macro
//! describes of it ([`Action`], [`ActionBody`]), and [`action`], the
//! step of the pipeline that runs it (its rules, its object read through
//! the mode's query when it is a detail action).

use serde_json::Value;

use super::read::{check_parameters, object};
use super::{Resource, authorize};
use crate::auth::BoxFuture;
use crate::auth::Ctx;
use crate::error::ApiError;
use crate::openapi::{Components, Parameter};
use crate::params::QueryParams;
use crate::view::{Host, Segments};

/// The HTTP method of an action, or of a plugin's route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// `GET`.
    Get,
    /// `POST`.
    Post,
    /// `PUT`.
    Put,
    /// `PATCH`.
    Patch,
    /// `DELETE`.
    Delete,
}

impl Method {
    /// Its name in lower case, as the OpenAPI document writes it (`get`).
    pub fn lower(self) -> &'static str {
        match self {
            Method::Get => "get",
            Method::Post => "post",
            Method::Put => "put",
            Method::Patch => "patch",
            Method::Delete => "delete",
        }
    }

    /// Its name, as a request sends it (`GET`).
    pub fn upper(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }
}

/// What an action handler receives.
pub struct ActionInput<H: Host> {
    /// The mode the permission rules gave this request: `()` on a view.
    pub mode: H::Mode,
    /// For a resource's detail action: the object, read from the mode's
    /// base query. Never on a view.
    pub object: Option<H::Object>,
    /// Its id.
    pub id: Option<H::Key>,
    /// The query string, read.
    pub params: QueryParams,
    /// The JSON body; `Null` when the request has none.
    pub body: Value,
    /// The segments of the path the route names (`{line}` of
    /// `lines/{line}`), as the URL has them: what `#[path]` arguments read.
    pub segments: Segments,
}

/// What the `#[actions]` macro writes for an action: it reads its
/// arguments from the [`ActionInput`] and answers JSON.
pub type ActionFn<H> =
    for<'a> fn(&'a Ctx, ActionInput<H>) -> BoxFuture<'a, Result<Value, ApiError>>;

/// An action of a resource or of a view. On a resource:
/// `GET|POST… /<path>/{id}/<its path>` when `detail`, `/<path>/<its path>`
/// otherwise; on a view, `/<view's path>/<its path>`, or the view's own
/// path when its path is empty. Its name is the action name the
/// permission rules refer to.
pub struct Action<H: Host> {
    /// Its name: the function's, what the rules name.
    pub name: &'static str,
    /// Whether it acts on one object (`#[action(detail)]`) or on the list.
    pub detail: bool,
    /// Its HTTP method.
    pub method: Method,
    /// Its part of the URL, after its host's (and the object's `{id}`):
    /// its name unless `#[action(path = "…")]` says otherwise, segments
    /// included (`lines/{line}`). Empty on a view: the view's own path.
    pub path: &'static str,
    /// What runs it.
    pub run: ActionFn<H>,
    /// The parameters it reads from the query string as typed values, for
    /// the OpenAPI document.
    pub parameters: fn() -> Vec<Parameter>,
    /// Its segments read (`#[path]`), before its rules: one that does
    /// not parse names nothing, a 404 whoever asks (a Django path
    /// converter that does not match).
    pub segments: fn(&crate::view::Segments) -> Result<(), ApiError>,
    /// The segments of its path it reads (`#[path]`), described.
    pub path_parameters: fn() -> Vec<Parameter>,
    /// The body it reads, described: none for an action without a body.
    pub body: Option<ActionBody>,
    /// What the OpenAPI document says of it: its first line the summary,
    /// the rest the description. The `#[action]` function's doc comment.
    pub description: &'static str,
    /// A GET whose answers the cache keeps and `ETags` tags, as a list's
    /// (`#[action(GET, cached)]`): its author says it reads only the
    /// database, through the resource's tables and those of `reads`.
    /// Ignored on another method.
    pub cached: bool,
    /// The tables a `cached` action's answer reads besides its resource's
    /// (`cached(Line, Station)`): a write to one makes it stale. A view's
    /// `cached` action names every table it reads.
    pub reads: &'static [&'static str],
    /// The tables of other resources it writes
    /// (`#[action(POST, touches(Invoice))]`): `x-touches` in the OpenAPI
    /// document, which the tests' client holds it to. `None` says nothing;
    /// an empty list, none.
    pub touches: Option<&'static [&'static str]>,
    /// The status of its answer: 200, or 201 for one that creates
    /// (`#[action(POST, status = 201)]`, zeste's `add_image`).
    pub status: u16,
    /// Its own throttling (`#[action(POST, throttle(user = "5/minute"))]`),
    /// in a budget of its own; `None`: counted in its host's.
    pub throttle: Option<crate::throttle::Declared>,
    /// The schema of its answer, for the OpenAPI document: its type's
    /// (`#[actions]` requires one).
    pub answer: fn(&mut Components) -> Value,
    /// What it reads and answers besides JSON (a file): nothing by
    /// default.
    pub transfer: super::Transfer,
    /// The refusals it says it may answer besides its success and zeste's
    /// own (`#[action(POST, answers(409, 422 = CompileErrors))]`), for
    /// the OpenAPI document: none by default.
    pub answers: &'static [ActionAnswer],
}

/// The body an action reads, for the OpenAPI document.
#[derive(Debug, Clone, Copy)]
pub struct ActionBody {
    /// Its schema, as it is read ([`crate::openapi::JsonSchema::read_schema`]).
    pub schema: fn(&mut Components) -> Value,
    /// Whether a request must send one (`#[body] x: Option<T>` need not).
    pub required: bool,
}

/// A status an action says it may answer (`answers(409)`,
/// `answers(422 = CompileErrors)`): a refusal of its own, which the
/// document lists, and the tests' client then accepts.
#[derive(Debug, Clone, Copy)]
pub struct ActionAnswer {
    /// The status: a 4xx, or a 5xx but 500.
    pub status: u16,
    /// Its body's schema, the type's; `None`: zeste's `Error`
    /// (`{"detail": "…"}`).
    pub schema: Option<fn(&mut Components) -> Value>,
}

/// Runs the action `name`. `id` is the object of a detail action;
/// `segments` the other segments its route names.
pub async fn action<R: Resource>(
    ctx: &Ctx,
    name: &str,
    id: Option<&str>,
    params: QueryParams,
    body: Value,
    segments: Segments,
) -> Result<Value, ApiError> {
    let ctx = &ctx.with_params(&params);
    // A list action and an object action may share a name (a real
    // Django application's `/producers/action` and `/producers/{id}/action`): the request's id
    // says which; else the name alone.
    let mut actions = R::actions();
    let at = actions
        .iter()
        .position(|a| a.name == name && a.detail == id.is_some())
        .or_else(|| actions.iter().position(|a| a.name == name))
        .ok_or(ApiError::NotFound)?;
    let action = actions.swap_remove(at);
    let ctx = &ctx.with_action(action.name);
    (action.segments)(&segments)?;
    let mode = authorize::<R>(ctx, name)?;
    check_parameters::<R>(ctx, &params, action.name)?;
    let object = match (action.detail, id) {
        (true, Some(id)) => Some(object::<R>(ctx, mode, id).await?),
        (true, None) => return Err(ApiError::NotFound),
        (false, _) => None,
    };
    let input = ActionInput {
        mode,
        id: object.as_ref().map(zeste_query::Keyed::key),
        object,
        params,
        body,
        segments,
    };
    (action.run)(ctx, input).await
}
