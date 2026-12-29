//! A resource as the web adapters call it.
//!
//! The pipeline is generic: it is compiled once per resource, because each
//! resource has its own model, output and filters. The routes are not:
//! extracting a request and building a response is the same work for every
//! resource. [`Served`] is the line between the two. An adapter is written
//! against `dyn Served` and compiled once, in this crate; a resource only
//! adds its own pipeline behind it.
//!
//! Without this line the web framework's handlers were compiled again for
//! every resource, which was most of the time an application took to build.

use crate::params::RawParams as _;
use std::marker::PhantomData;
use std::sync::Arc;

use serde_json::Value;

use crate::auth::{BoxFuture, Ctx};
use crate::error::ApiError;
use crate::params::QueryParams;
use zeste_query::Model;

use crate::call::Answer;
use crate::export::{self, Format};
use crate::fields::FieldSet;
use crate::resource::{self, Method, OptionValue, Serializer, Writes};
use crate::view::Segments;

/// What a [`Served`] is: a resource, or a view (an endpoint is a view of
/// one action, written as a function).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A resource: its list, its objects, its actions.
    Resource,
    /// A view: its actions only, under its path.
    View,
    /// An endpoint: a view of one action, written as a function.
    Endpoint,
}

impl Kind {
    /// `resource`, `view` or `endpoint`: how `zeste check` names it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Resource => "resource",
            Kind::View => "view",
            Kind::Endpoint => "endpoint",
        }
    }
}

/// An action of a resource or a view, as a route.
#[derive(Debug, Clone, Copy)]
pub struct ActionRoute {
    /// Its name: the function's.
    pub name: &'static str,
    /// Whether it acts on one object (`/<path>/{id}/<action>`) or on the list.
    pub detail: bool,
    /// Its HTTP method.
    pub method: Method,
    /// Its part of the URL ([`Action::path`](crate::Action::path)).
    pub path: &'static str,
    /// A GET whose answers may be kept ([`Action::cached`](crate::Action::cached)).
    pub cached: bool,
    /// The tables such an answer reads besides its host's
    /// ([`Action::reads`](crate::Action::reads)).
    pub reads: &'static [&'static str],
    /// The status of its answer ([`Action::status`](crate::Action::status)).
    pub status: u16,
    /// Its own throttling ([`Action::throttle`](crate::Action::throttle)).
    pub throttle: Option<crate::throttle::Declared>,
    /// What it reads and answers besides JSON ([`Action::transfer`](crate::Action::transfer)).
    pub transfer: crate::Transfer,
}

impl ActionRoute {
    /// The route of `action`.
    pub fn of<H: crate::view::Host>(action: &crate::Action<H>) -> ActionRoute {
        ActionRoute {
            name: action.name,
            detail: action.detail,
            method: action.method,
            path: action.path,
            cached: action.cached && action.method == Method::Get,
            reads: action.reads,
            status: action.status,
            throttle: action.throttle,
            transfer: action.transfer,
        }
    }

    /// Its URL, under its host's path: `/stations/{id}/count`,
    /// `/dashboard/delays`, `/dashboard` for a view's action whose path is
    /// empty.
    pub fn url(&self, kind: Kind, host: &str) -> String {
        match (kind, self.detail, self.path.is_empty()) {
            (Kind::Resource, true, _) => format!("/{host}/{{id}}/{}", self.path),
            (_, _, true) => format!("/{host}"),
            _ => format!("/{host}/{}", self.path),
        }
    }

    /// The operation a call of it is.
    pub fn operation(&self) -> crate::call::Operation {
        crate::call::Operation::Action {
            name: self.name,
            method: self.method,
            cached: self.cached,
            reads: self.reads,
            status: self.status,
            throttle: self.throttle,
            transfer: self.transfer,
        }
    }
}

/// A route of a resource or a view, in the form its domain's
/// [`TrailingSlash`](crate::TrailingSlash) says: what the adapters mount,
/// zeste's dispatcher matches, `check` and `zeste routes` read.
#[derive(Clone)]
pub struct ServedRoute {
    /// Its HTTP method.
    pub method: Method,
    /// `/stations/{id}`, or `/stations/{id}/`.
    pub url: String,
    /// What it serves.
    pub operation: crate::call::Operation,
}

/// The routes of `served` in the form `slash` says: a resource's list and
/// its objects (`GET` and `POST /<path>`, `GET`, `PUT`, `PATCH` and
/// `DELETE /<path>/{id}`), then the actions of a resource or a view, in
/// the order they were declared.
pub fn routes(served: &dyn Served, slash: crate::TrailingSlash) -> Vec<ServedRoute> {
    use crate::call::Operation;
    let (kind, path) = (served.kind(), served.path());
    let mut out = Vec::new();
    if kind == Kind::Resource {
        let (list, object) = (format!("/{path}"), format!("/{path}/{{id}}"));
        for (method, url, operation) in [
            (Method::Get, &list, Operation::List),
            (Method::Post, &list, Operation::Create),
            (Method::Get, &object, Operation::Retrieve),
            (Method::Put, &object, Operation::Update { partial: false }),
            (Method::Patch, &object, Operation::Update { partial: true }),
            (Method::Delete, &object, Operation::Destroy),
        ] {
            out.push(ServedRoute {
                method,
                url: slash.apply(url),
                operation,
            });
        }
    }
    for action in served.actions() {
        out.push(ServedRoute {
            method: action.method,
            url: slash.apply(&action.url(kind, path)),
            operation: action.operation(),
        });
    }
    out
}

/// The path of what `served` serves: a nested form's resource's own
/// (`wagons` for `trains/{train}/wagons`), what its throttle counts by.
pub fn own_path(served: &dyn Served) -> &'static str {
    #[cfg(feature = "nested-routes")]
    if let Some(info) = served.nesting() {
        return info.resource;
    }
    served.path()
}

/// The JSON of an answer, already written.
pub type Body = Vec<u8>;

/// What the adapters serve: a resource ([`Serve`]) or a view
/// ([`ServeView`](crate::view::ServeView)), which answers its actions only.
pub trait Served: Send + Sync + 'static {
    /// Its path, under its domain: `network/stations`.
    fn path(&self) -> &'static str;
    /// A resource, a view or an endpoint.
    fn kind(&self) -> Kind {
        Kind::Resource
    }
    /// Its actions, in the order they were declared.
    fn actions(&self) -> Vec<ActionRoute>;
    /// The table of the resource's model.
    fn table(&self) -> &'static str;
    /// The tables its answers are read from ([`Serializer::tables`]).
    fn tables(&self) -> Vec<&'static str>;
    /// The tables a list or a retrieve with these parameters reads: what
    /// its selected fields read too ([`Serializer::tables_for`]). `None`
    /// when a selected field's cannot be told.
    fn tables_for(&self, ctx: &Ctx, params: &QueryParams) -> Option<Vec<&'static str>>;
    /// Its options, for the plugins ([`Resource::options`](crate::Resource::options)).
    fn options(&self) -> &'static [(&'static str, OptionValue)];
    /// The Rust type of the resource, for a plugin configured by type.
    fn type_id(&self) -> std::any::TypeId;
    /// The group slugs and patterns its rules and its answers' fields
    /// name (`group("…")`).
    fn groups(&self) -> Vec<&'static str> {
        Vec::new()
    }
    /// The PostgreSQL extensions its search needs (`unaccent`), once each:
    /// what `check` requires a domain to declare.
    fn extensions(&self) -> Vec<&'static str> {
        Vec::new()
    }
    /// What `check` says of its pagination, the application's defaults
    /// and tables given: the problems (an ordering a cursor cannot follow)
    /// and the warnings (no index for the cursor to read).
    fn pagination_problems(
        &self,
        _defaults: crate::pagination::Paging,
        _tables: &[zeste_query::Table],
    ) -> (Vec<String>, Vec<String>) {
        (Vec::new(), Vec::new())
    }
    /// The most rows its list answers when it is not paginated
    /// (`pagination = none`, its own or the application's): what `dbcheck`
    /// compares with its table's size. `None` for a paginated list.
    fn max_rows(&self, _defaults: crate::pagination::Paging) -> Option<u64> {
        None
    }
    /// Its throttling (`throttle(..)` in its attribute): the application's
    /// when it says none.
    fn throttle(&self) -> Option<crate::throttle::Declared> {
        None
    }
    /// The largest body its creations and updates read, in bytes
    /// (`#[resource(body_limit = "64 MiB")]`): `ZESTE_BODY_LIMIT` when it
    /// says none.
    fn body_limit(&self) -> Option<u64> {
        None
    }
    /// What a nested form says of itself ([`ServeNested`](crate::nesting::ServeNested)):
    /// `None` for a resource's own routes, a view, an endpoint.
    #[cfg(feature = "nested-routes")]
    fn nesting(&self) -> Option<&crate::nesting::Info> {
        None
    }
    /// The context a request of a nested form running `action` is served
    /// in: the resource's rules asked first (a 401 or a 403, as on its own
    /// routes), then each of its parents (its route's `segments`) read, a
    /// 404 for one the user may not see. `None` for what is not nested.
    #[cfg(feature = "nested-routes")]
    fn within<'a>(
        &'a self,
        _ctx: &'a Ctx,
        _segments: &'a Segments,
        _action: &'a str,
    ) -> BoxFuture<'a, Result<Option<Ctx>, ApiError>> {
        Box::pin(async { Ok(None) })
    }
    /// Its rules: who each lets in, for which actions. What `check` reads.
    fn who_may(&self) -> Vec<(crate::Who, crate::Actions)> {
        Vec::new()
    }
    /// The rule that lets this request run `action`, by its place among
    /// the resource's rules: what gives it its mode.
    fn rule(&self, ctx: &Ctx, action: &str) -> Option<usize>;
    /// A list: the page the request asks for, as JSON.
    fn list<'a>(
        &'a self,
        ctx: &'a Ctx,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Body, ApiError>>;
    /// The object `id`, as JSON.
    fn retrieve<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Body, ApiError>>;
    /// A creation from `body`: the object created, as JSON.
    fn create<'a>(
        &'a self,
        ctx: &'a Ctx,
        params: &'a QueryParams,
        body: &'a Value,
    ) -> BoxFuture<'a, Result<Body, ApiError>>;
    /// A replacement, or a change when `partial`: the object afterwards, as
    /// JSON.
    fn update<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
        body: &'a Value,
        partial: bool,
    ) -> BoxFuture<'a, Result<Body, ApiError>>;
    /// A deletion: what it did, or `None` for an empty answer (204).
    fn destroy<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Option<Value>, ApiError>>;
    /// The action `name`, on the object `id` for an object's action: its
    /// answer.
    fn action<'a>(
        &'a self,
        ctx: &'a Ctx,
        name: &'a str,
        id: Option<&'a str>,
        params: QueryParams,
        body: Value,
        segments: Segments,
    ) -> BoxFuture<'a, Result<Value, ApiError>>;
    /// A list (or the object `id`) in `format`: see [`crate::export`].
    fn export<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: Option<&'a str>,
        params: &'a QueryParams,
        format: Arc<dyn Format>,
    ) -> BoxFuture<'a, Result<Answer, ApiError>>;
}

/// The resource `R` behind [`Served`].
pub struct Serve<R>(PhantomData<fn() -> R>);

impl<R> Default for Serve<R> {
    fn default() -> Self {
        Serve(PhantomData)
    }
}

impl<R: Writes> Served for Serve<R> {
    fn path(&self) -> &'static str {
        R::PATH
    }

    fn table(&self) -> &'static str {
        <R::Model as Model>::TABLE
    }

    fn tables(&self) -> Vec<&'static str> {
        let mut tables = <R::Out as Serializer>::tables();
        tables.sort_unstable();
        tables.dedup();
        tables
    }

    fn tables_for(&self, ctx: &Ctx, params: &QueryParams) -> Option<Vec<&'static str>> {
        // Every field the request may select (a mode's hidden ones
        // included): what it reads cannot be less.
        let fields = crate::fields::FieldSet::from_params(
            <R::Out as Serializer>::FIELDS,
            <R::Out as Serializer>::ALIASES,
            params,
            R::UNKNOWN_FIELDS,
            ctx.user.as_ref(),
        )
        .ok()?;
        <R::Out as Serializer>::tables_for(&fields)
    }

    fn throttle(&self) -> Option<crate::throttle::Declared> {
        R::THROTTLE
    }

    fn body_limit(&self) -> Option<u64> {
        R::BODY_LIMIT
    }

    fn who_may(&self) -> Vec<(crate::Who, crate::Actions)> {
        R::rules()
            .iter()
            .map(|rule| (rule.who, rule.actions))
            .collect()
    }

    fn options(&self) -> &'static [(&'static str, OptionValue)] {
        R::options()
    }

    fn pagination_problems(
        &self,
        defaults: crate::pagination::Paging,
        tables: &[zeste_query::Table],
    ) -> (Vec<String>, Vec<String>) {
        let (mut problems, warnings) = crate::pagination::problems::<R>(defaults, tables);
        problems.extend(crate::resource::lookup_problems::<R>(tables));
        (problems, warnings)
    }

    fn max_rows(&self, defaults: crate::pagination::Paging) -> Option<u64> {
        unpaged_by::<R>(defaults).then(|| R::PAGE.most_rows(defaults))
    }

    fn extensions(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = R::search()
            .iter()
            .filter_map(|field| field.mode.extension())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<R>()
    }

    fn rule(&self, ctx: &Ctx, action: &str) -> Option<usize> {
        crate::permissions::rule_index(&R::rules(), ctx.user.as_ref(), action)
    }

    fn groups(&self) -> Vec<&'static str> {
        let mut groups: Vec<&'static str> = Vec::new();
        for rule in R::rules() {
            if let crate::Who::Group(patterns) = rule.who {
                groups.extend(patterns);
            }
        }
        groups.extend(<R::Out as crate::Serializer>::GROUPS);
        groups.sort_unstable();
        groups.dedup();
        groups
    }

    fn actions(&self) -> Vec<ActionRoute> {
        R::actions().iter().map(ActionRoute::of).collect()
    }

    fn list<'a>(
        &'a self,
        ctx: &'a Ctx,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        Box::pin(async move {
            // Without pagination, a bare array of every row.
            match unpaged::<R>(ctx) {
                true => {
                    let rows = resource::list_every_row::<R>(ctx, params).await?;
                    crate::files::serialize(ctx, rows).await
                }
                false => {
                    crate::files::serialize(ctx, resource::list::<R>(ctx, params).await?).await
                }
            }
        })
    }

    fn retrieve<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        Box::pin(async move {
            crate::files::serialize(ctx, resource::retrieve::<R>(ctx, id, params).await?).await
        })
    }

    fn create<'a>(
        &'a self,
        ctx: &'a Ctx,
        params: &'a QueryParams,
        body: &'a Value,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        Box::pin(async move {
            crate::files::serialize(ctx, resource::create::<R>(ctx, params, body).await?).await
        })
    }

    fn update<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
        body: &'a Value,
        partial: bool,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        Box::pin(async move {
            crate::files::serialize(
                ctx,
                resource::update::<R>(ctx, id, params, body, partial).await?,
            )
            .await
        })
    }

    fn destroy<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: &'a str,
        params: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Option<Value>, ApiError>> {
        Box::pin(resource::destroy::<R>(ctx, id, params))
    }

    fn action<'a>(
        &'a self,
        ctx: &'a Ctx,
        name: &'a str,
        id: Option<&'a str>,
        params: QueryParams,
        body: Value,
        segments: Segments,
    ) -> BoxFuture<'a, Result<Value, ApiError>> {
        Box::pin(resource::action::<R>(ctx, name, id, params, body, segments))
    }

    fn export<'a>(
        &'a self,
        ctx: &'a Ctx,
        id: Option<&'a str>,
        params: &'a QueryParams,
        format: Arc<dyn Format>,
    ) -> BoxFuture<'a, Result<Answer, ApiError>> {
        Box::pin(async move {
            let mut defs = R::exports();
            let def = match params.value("export") {
                Some(name) => Some(defs.iter().position(|d| d.name == name).ok_or_else(|| {
                    let name = name.to_string();
                    ApiError::BadRequest(crate::Msg::NoExport { name }.into())
                })?),
                None => (!defs.is_empty()).then_some(0),
            };
            let params = params.without(&export::PARAMS);
            // A list in CSV, sent as its rows come: not capped.
            if export::streamable(format.as_ref(), id, def.and_then(|i| defs.get(i)))
                && !asks_a_page::<R>(ctx, &params)
            {
                let def = def.map(|i| defs.swap_remove(i));
                return export::streamed::<R>(ctx, &params, def, format).await;
            }
            let def = def.and_then(|i| defs.get(i));
            let rows = exported_rows::<R>(ctx, id, &params).await?;
            let (rows, json) = export::json_of(ctx, rows).await?;
            let fields = FieldSet::from_params(
                <R::Out as Serializer>::FIELDS,
                <R::Out as Serializer>::ALIASES,
                &params,
                R::UNKNOWN_FIELDS,
                ctx.user.as_ref(),
            )?;
            let sheet = match def {
                Some(def) => export::build(def, &rows, &json, &fields),
                None => export::every_field(
                    R::PATH,
                    &json,
                    &<R::Out as Serializer>::FIELDS
                        .iter()
                        .map(|f| f.name)
                        .collect::<Vec<_>>(),
                ),
            };
            let bytes = format.write(&sheet).map_err(ApiError::Internal)?;
            Ok(attachment(R::PATH, id, format.as_ref(), bytes))
        })
    }
}

/// The rows an export of `R` holds: the object `id`, or the list's rows,
/// every one unless the request asks for a page: by its size, its number
/// (pages of the largest size), its limit, its offset or its cursor.
async fn exported_rows<R: Writes>(
    ctx: &Ctx,
    id: Option<&str>,
    params: &QueryParams,
) -> Result<Vec<R::Out>, ApiError> {
    if let Some(id) = id {
        return Ok(vec![resource::retrieve::<R>(ctx, id, params).await?]);
    }
    if !asks_a_page::<R>(ctx, params) {
        return resource::list_every_row::<R>(ctx, params).await;
    }
    let sized = [
        crate::pagination::PAGE_SIZE_PARAM,
        crate::pagination::LIMIT_PARAM,
    ]
    .iter()
    .any(|name| params.get(name).is_some());
    let params = match sized {
        true => params.clone(),
        false => {
            let max = R::PAGE.max_size.to_string();
            params
                .with(crate::pagination::PAGE_SIZE_PARAM, &max)
                .with(crate::pagination::LIMIT_PARAM, &max)
        }
    };
    Ok(resource::list::<R>(ctx, &params).await?.results)
}

/// Does the export ask for a page of the list (its size, its number, a
/// limit, an offset, a cursor)? A list without pagination has none.
fn asks_a_page<R: crate::Resource>(ctx: &Ctx, params: &QueryParams) -> bool {
    !unpaged::<R>(ctx)
        && crate::pagination::PARAMS
            .iter()
            .any(|name| params.get(name).is_some())
}

/// `R`'s list is not paginated (`pagination = none`, its own or the
/// application's): it answers a bare array.
fn unpaged<R: crate::Resource>(ctx: &Ctx) -> bool {
    unpaged_by::<R>(crate::pagination::Paging::of(ctx))
}

/// The same, the application's defaults given.
fn unpaged_by<R: crate::Resource>(defaults: crate::pagination::Paging) -> bool {
    R::PAGE.pagination(defaults) == crate::pagination::Pagination::None
}

/// The export's answer: its bytes as an attachment named after the
/// resource's `path`, and the object's key or today's date.
fn attachment(path: &str, id: Option<&str>, format: &dyn Format, bytes: Vec<u8>) -> Answer {
    let mut answer = Answer::new(200);
    answer.set_header("content-type", format.content_type());
    let name = match id {
        Some(id) => format!("{path}-{id}"),
        None => format!("{path}-{}", jiff::Timestamp::now().strftime("%Y-%m-%d")),
    };
    answer.set_header(
        "content-disposition",
        format!("attachment; filename=\"{name}.{}\"", format.extension()),
    );
    answer.body = bytes;
    answer
}
