//! The reads of the pipeline: the field set a request asks for
//! ([`field_set`]), the typed parameters read and checked, an output
//! serialized in that set ([`serialize`]), an object by the key in the URL
//! ([`object`]), a list's query (filters, behaviours, search, ordering:
//! [`list_query`]) and its page ([`list`]), a retrieve ([`retrieve`]).

use zeste_query::{Key, KeyOf, Keyed, Model, Prefix, Query};

use super::{FilterSet, Resource, Serializer, answers, authorize, base_query};
use crate::auth::Ctx;
use crate::error::ApiError;
use crate::fields::{FieldSet, UnknownFields};
use crate::operations::Operations;
use crate::pagination::Page;
use crate::parameters::ParameterSet;
use crate::params::{Parser, QueryParams};
use crate::search::{self};

pub(super) fn field_set<R: Resource>(
    ctx: &Ctx,
    mode: R::Mode,
    params: &QueryParams,
) -> Result<FieldSet, ApiError> {
    let mut fields = FieldSet::from_params(
        R::Out::FIELDS,
        R::Out::ALIASES,
        params,
        R::UNKNOWN_FIELDS,
        ctx.user.as_ref(),
    )?;
    fields.hide(R::hidden_fields(mode));
    Ok(fields)
}

/// Reads, into `ctx`, the typed parameters `R` reads in `operation`:
/// what does not parse is recorded in `parser`.
fn read_parameters<R: Resource>(ctx: &Ctx, parser: &mut Parser<'_>, operation: &str) {
    let mut set = ParameterSet::default();
    R::parameters(&mut set);
    set.read(ctx, parser, operation);
}

/// The same with a parser of its own: a 400 for what does not parse.
pub(super) fn check_parameters<R: Resource>(
    ctx: &Ctx,
    params: &QueryParams,
    operation: &str,
) -> Result<(), ApiError> {
    let mut parser = Parser::new(params);
    read_parameters::<R>(ctx, &mut parser, operation);
    parser.finish()
}

/// Loads what the fields need and builds the outputs.
pub async fn serialize<S: Serializer>(
    ctx: &Ctx,
    rows: Vec<S::Model>,
    fields: &FieldSet,
) -> Result<Vec<S>, ApiError> {
    let mut loaded = S::load(ctx, &rows, fields).await?;
    Ok(rows
        .into_iter()
        .map(|row| S::build(row, &mut loaded, fields))
        .collect())
}

/// `rows` as `S`, outside any resource: the fields the request asks for
/// (`fields`, `include`, `omit`, an unknown one a 400) and the typed
/// parameters `S`'s loaders read, from `ctx.params`. zeste-auth's `GET
/// /auth/me` answers the application's serializer so.
pub async fn serialize_asked<S: Serializer>(
    ctx: &Ctx,
    rows: Vec<S::Model>,
) -> Result<Vec<S>, ApiError> {
    let mut set = ParameterSet::default();
    S::parameters(&mut set);
    let mut parser = Parser::new(&ctx.params);
    set.read(ctx, &mut parser, "retrieve");
    parser.finish()?;
    let fields = FieldSet::from_params(
        S::FIELDS,
        S::ALIASES,
        &ctx.params,
        UnknownFields::Reject,
        ctx.user.as_ref(),
    )?;
    serialize::<S>(ctx, rows, &fields).await
}

/// One object of `R` as a request in `mode` reads it: what an action returns
/// after changing it.
pub async fn serialize_one<R: Resource>(
    ctx: &Ctx,
    mode: R::Mode,
    row: R::Model,
    params: &QueryParams,
) -> Result<R::Out, ApiError> {
    let ctx = &ctx.with_params(params);
    let fields = field_set::<R>(ctx, mode, params)?;
    let mut out = serialize::<R::Out>(ctx, vec![row], &fields).await?;
    Ok(out.remove(0))
}

/// The key of an object of `M` in a URL: with its model's prefix when it
/// has one (`/storages/stor_10`). What cannot be one is not found.
pub fn key_in_url<M: Keyed>(id: &str) -> Option<KeyOf<M>> {
    match M::PREFIX {
        Some(prefix) => <KeyOf<M> as Key>::parse(crate::keys::strip(prefix, id)?),
        None => <KeyOf<M> as Key>::parse(id),
    }
}

pub(super) async fn object<R: Resource>(
    ctx: &Ctx,
    mode: R::Mode,
    id: &str,
) -> Result<R::Model, ApiError> {
    ctx.db
        .first(&base_query::<R>(ctx, mode).filter(object_in_url::<R>(id)?))
        .await?
        .ok_or(ApiError::NotFound)
}

/// The condition on the object a URL names: its key, or its lookup field
/// ([`Resource::LOOKUP`]). An id that cannot be a key is simply not found.
pub(super) fn object_in_url<R: Resource>(id: &str) -> Result<zeste_query::Cond, ApiError> {
    if let Some(cond) = R::lookup(id) {
        return Ok(cond);
    }
    let id = key_in_url::<R::Model>(id).ok_or(ApiError::NotFound)?;
    let pk = Prefix::root::<R::Model>().col::<KeyOf<R::Model>>(R::Model::PK);
    Ok(pk.eq(id))
}

/// The rows a list of `R` shows in `mode`, unordered: the mode's query,
/// the filters, the behaviours' filters, the search; the filters' and the
/// typed parameters' errors a 400.
pub(super) fn filtered<R: Resource>(
    ctx: &Ctx,
    mode: R::Mode,
    params: &QueryParams,
) -> Result<Query<R::Model>, ApiError> {
    let mut parser = Parser::new(params);
    let filters = R::Filters::parse(&mut parser);
    read_parameters::<R>(ctx, &mut parser, "list");
    parser.finish()?;
    let mut query =
        R::behaviours_filter(filters.apply(base_query::<R>(ctx, mode), params, ctx), ctx);
    if let Some(cond) = search::condition(&R::search(), params) {
        query = query.filter(cond);
    }
    Ok(query)
}

/// The query a list of `R` runs before its page, for an action that
/// answers about the rows the list would show (a map of them, their
/// counts): the mode's query, the filters, the behaviours' filters, the
/// search, the ordering asked for (or the default), the key closing it.
/// A filter that does not read is a 400, as on the list.
///
/// ```ignore
/// # // from: examples/api/src/stations/views.rs#geojson
/// /// The list as a map's layer: the same filters, search and ordering.
/// #[action(GET)]
/// pub async fn geojson(ctx: &Ctx, params: &QueryParams) -> Result<FeatureCollection, ApiError> {
///     let query = resource::list_query::<StationResource>(ctx, (), params)?;
///     let query = query.select((Station::id(), Station::position()));
///     let rows = ctx.db.rows(&query).await?;
///     let features = rows.into_iter().map(|(id, at)| Feature::new(id, at));
///     Ok(FeatureCollection::new(features.collect()))
/// }
/// ```
pub fn list_query<R: Resource>(
    ctx: &Ctx,
    mode: R::Mode,
    params: &QueryParams,
) -> Result<Query<R::Model>, ApiError> {
    let pk = Prefix::root::<R::Model>().col::<KeyOf<R::Model>>(R::Model::PK);
    Ok(filtered::<R>(ctx, mode, params)?
        .order_by(R::ordering().resolve(ctx))
        .order_by([pk.asc()]))
}

/// `GET /<path>`.
pub async fn list<R: Resource>(ctx: &Ctx, params: &QueryParams) -> Result<Page<R::Out>, ApiError> {
    let ctx = &ctx.with_params(params).with_action("list");
    let mode = authorize::<R>(ctx, "list")?;
    answers::<R>(Operations::LIST)?;
    // Everything the request can get wrong is checked before the first query.
    let fields = field_set::<R>(ctx, mode, params)?;
    let query = filtered::<R>(ctx, mode, params)?;
    let (ordering, order) = list_order::<R>(ctx);
    let columns = R::Out::columns(&fields);
    let (nav, rows) =
        crate::pagination::page_of(ctx, query, order, &ordering, R::PAGE, columns.as_deref())
            .await?;
    let results = serialize::<R::Out>(ctx, rows, &fields).await?;
    Ok(Page::new(nav, results))
}

/// Every row of the list the request asks for, up to the resource's
/// largest page, or its `max_rows` without pagination (more is a 400):
/// what an export of the list reads, and what a list without pagination
/// answers. One query from the start, whatever the list's pagination.
pub async fn list_every_row<R: Resource>(
    ctx: &Ctx,
    params: &QueryParams,
) -> Result<Vec<R::Out>, ApiError> {
    let ctx = &ctx.with_params(params).with_action("list");
    let mode = authorize::<R>(ctx, "list")?;
    answers::<R>(Operations::LIST)?;
    let fields = field_set::<R>(ctx, mode, params)?;
    let query = filtered::<R>(ctx, mode, params)?;
    let (_, order) = list_order::<R>(ctx);
    let columns = R::Out::columns(&fields);
    let rows =
        crate::pagination::every_row(ctx, R::PATH, query, order, R::PAGE, columns.as_deref())
            .await?;
    serialize::<R::Out>(ctx, rows, &fields).await
}

/// A list's rows as they come ([`list_streamed`]): read by batches, each
/// [`serialize`]d in `ctx` with `fields`.
pub struct Streamed<M> {
    /// The request's context, as the list was authorized in.
    pub ctx: Ctx,
    /// The rows, in the list's order.
    pub rows: zeste_db::Rows<M>,
    /// The fields the request asks for, the mode's hidden ones left out.
    pub fields: FieldSet,
}

/// Every row of the list the request asks for, as it comes: a streamed
/// export. Not capped by the list's most rows; capped by the
/// application's `export_max_rows` when it says one (counted first: a 400
/// beyond).
pub async fn list_streamed<R: Resource>(
    ctx: &Ctx,
    params: &QueryParams,
) -> Result<Streamed<R::Model>, ApiError> {
    let ctx = ctx.with_params(params).with_action("list");
    let mode = authorize::<R>(&ctx, "list")?;
    answers::<R>(Operations::LIST)?;
    let fields = field_set::<R>(&ctx, mode, params)?;
    let query = filtered::<R>(&ctx, mode, params)?;
    if let Some(max) = crate::pagination::Paging::of(&ctx).export_max_rows {
        let count = ctx.db.count(&query).await?;
        if count as u64 > max {
            let msg = crate::Msg::TooManyExported { count, max };
            return Err(ApiError::BadRequest(msg.into()));
        }
    }
    let (_, order) = list_order::<R>(&ctx);
    let query = query.order_by(order);
    let rows = match R::Out::columns(&fields) {
        Some(columns) => ctx.db.stream_partial_named(&query, &columns),
        None => ctx.db.stream(&query),
    };
    Ok(Streamed { ctx, rows, fields })
}

/// The ordering of a list, named, the primary key closing it: pages never
/// overlap, and a cursor names one row.
///
/// The key ascending; for a cursor, in the direction of the ordering's
/// last term (`-date` is `date DESC, id DESC`): one direction, which a
/// row comparison and an index read backwards serve.
fn list_order<R: Resource>(ctx: &Ctx) -> (String, Vec<zeste_query::OrderItem>) {
    let pk = Prefix::root::<R::Model>().col::<KeyOf<R::Model>>(R::Model::PK);
    let (name, mut order) = R::ordering().resolve_named(ctx);
    let cursor = R::PAGE.pagination(crate::pagination::Paging::of(ctx))
        == crate::pagination::Pagination::Cursor;
    let desc = cursor && order.last().is_some_and(|last| last.desc);
    order.push(if desc { pk.desc() } else { pk.asc() });
    (name, order)
}

/// `GET /<path>/{id}`.
pub async fn retrieve<R: Resource>(
    ctx: &Ctx,
    id: &str,
    params: &QueryParams,
) -> Result<R::Out, ApiError> {
    let ctx = &ctx.with_params(params).with_action("retrieve");
    let mode = authorize::<R>(ctx, "retrieve")?;
    answers::<R>(Operations::RETRIEVE)?;
    let fields = field_set::<R>(ctx, mode, params)?;
    check_parameters::<R>(ctx, params, "retrieve")?;
    let query = base_query::<R>(ctx, mode)
        .filter(object_in_url::<R>(id)?)
        .limit(1);
    let row = read::<R>(ctx, &query, &fields).await?.pop();
    let row = row.ok_or(ApiError::NotFound)?;
    let mut out = serialize::<R::Out>(ctx, vec![row], &fields).await?;
    Ok(out.remove(0))
}

/// The rows of a query, with only the columns the selected fields read.
async fn read<R: Resource>(
    ctx: &Ctx,
    query: &Query<R::Model>,
    fields: &FieldSet,
) -> Result<Vec<R::Model>, ApiError> {
    Ok(match R::Out::columns(fields) {
        // The serializer reads the columns it asked for, and only reads.
        Some(columns) => ctx
            .db
            .all_partial_named(query, &columns)
            .await?
            .into_iter()
            .map(zeste_db::Partial::into_inner_unchecked)
            .collect(),
        None => ctx.db.all(query).await?,
    })
}
