//! What a resource declares, and the pipeline that serves it.
//!
//! list:     permission → mode → base query → filters → search → count →
//!           ordering → page → field selection → batch loading →
//!           serialization
//! retrieve: permission → mode → base query → primary key → field selection
//!           → loading → serialization
//! action:   permission → mode → (object from the base query) → handler
//! create:   permission → mode → validation → insert → still in the mode's
//!           scope? → serialization
//! update:   permission → mode → object from the base query → validation →
//!           update → still in scope? → serialization
//! destroy:  permission → mode → object from the base query → delete
//!
//! The [`Resource`] trait, its base query and the first steps every
//! operation shares (its rules, the operations it answers) are here; the
//! rest by concern: `serializer.rs` ([`Serializer`], [`FilterSet`]),
//! `action.rs` (an action and its step), `read.rs` (the list, the retrieve,
//! the serialization), `write.rs` ([`Writes`], a creation, a deletion),
//! `update.rs` (an update, and what an input inserts).

mod action;
mod read;
#[cfg(feature = "vector")]
pub mod semantic;
mod serializer;
#[cfg(feature = "vector")]
pub mod similar;
mod transfer;
mod update;
mod write;

use zeste_db::{FromPartialRow, FromRow};
use zeste_query::{Insert, Model, Query, Update};

use crate::error::ApiError;
use crate::fields::UnknownFields;
use crate::input::Input;
use crate::operations::Operations;
use crate::ordering::Ordering;
use crate::pagination::PageConfig;
use crate::parameters::ParameterSet;
use crate::permissions::{self, Rule};
use crate::search::SearchField;

pub use crate::auth::Ctx;
pub use action::{Action, ActionAnswer, ActionBody, ActionFn, ActionInput, Method, action};
pub use read::{
    Streamed, key_in_url, list, list_every_row, list_query, list_streamed, retrieve, serialize,
    serialize_asked, serialize_one,
};
pub use serializer::{FilterSet, Serializer};
pub use transfer::{FileAnswer, FormPart, PartKind, Parts, Transfer};
pub use update::{
    insert_from, insert_input, update, update_as, update_from, update_input, update_input_with,
    whole_row,
};
pub use write::{
    DeleteAnswer, Deleted, NoContent, Writes, create, destroy, json_body, write_error,
};

/// A model exposed over HTTP. The `Resource` derive will emit this from the
/// `#[resource(...)]` and `#[permissions(...)]` attributes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a resource",
    label = "neither a resource nor a view",
    note = "derive `Resource` on `{Self}`, or `View` for an endpoint that is not a model's: \
            `#[actions]` is written on the `impl` block of either"
)]
pub trait Resource: Sized + 'static {
    /// Its model: the table it serves, with what the pipeline needs of it
    /// (its key, its writes, its hooks, its rows read whole or in part).
    type Model: Model
        + zeste_query::Keyed
        + zeste_query::ModelWrites
        + zeste_db::hooks::ModelHooks
        + FromRow
        + FromPartialRow
        + Send
        + Sync;
    /// Its output: what a list and a retrieve answer, and the writes after
    /// them.
    type Out: Serializer<Model = Self::Model>;
    /// Its filters, read from the query string of a list (`()` for none).
    type Filters: FilterSet<Self::Model>;
    /// What a client may send to create or change an object; `NoInput` for
    /// a read-only resource.
    type In: Input<Model = Self::Model>;
    /// The permission modes of this resource (`()` when it has only one).
    type Mode: Copy + Send + Sync + 'static;
    /// What a deletion answers: [`NoContent`] (a 204), or a type of its own
    /// (`#[resource(delete(answer = Consequences))]`), which
    /// [`Writes::deleting`] gives.
    type Deletion: DeleteAnswer;

    /// URL segment: `storages` serves `/storages` and `/storages/{id}`.
    const PATH: &'static str;
    /// What the OpenAPI document says of the resource (its tag): the
    /// struct's doc comment.
    const DESCRIPTION: &'static str = "";
    /// Its name for readers (`#[resource(title = "Stations")]`): the tag's
    /// `x-displayName`, and the noun of its summaries ("List stations").
    /// Empty: made from its path's last segment.
    const TITLE: &'static str = "";
    /// One of its objects, with its article, as the summaries say it
    /// (`#[resource(one = "a station")]`: "Retrieve a station"). Empty:
    /// made from its model's name.
    const ONE: &'static str = "";
    /// The resource its table's keys name in the OpenAPI document
    /// (`x-resource`), when several serve the table (`#[resource(main)]`).
    const MAIN: bool = false;
    /// The tables of other resources its writes change, in its hooks
    /// (`#[resource(touches(Invoice))]`): `x-touches` in the OpenAPI
    /// document. `None` says nothing; an empty list, none.
    const TOUCHES: Option<&'static [&'static str]> = None;
    /// What its writes may refuse with, in its hooks, besides zeste's
    /// refusals (`#[resource(answers(409))]`): listed by each of them in the
    /// OpenAPI document.
    const ANSWERS: &'static [ActionAnswer] = &[];
    /// Its pagination: sizes, mode and count
    /// (`#[resource(page_size = 50, pagination = cursor, count = none)]`);
    /// the application's mode and count when it does not say them.
    const PAGE: PageConfig = PageConfig::DEFAULT;
    /// Its throttling (`#[resource(throttle(user = "200/minute"))]`): one
    /// budget for its operations and its actions without their own;
    /// `None`, the application's.
    const THROTTLE: Option<crate::throttle::Declared> = None;
    /// The largest body its creations and updates read, in bytes
    /// (`body_limit = "64 MiB"`): `ZESTE_BODY_LIMIT` when it says none.
    const BODY_LIMIT: Option<u64> = None;
    /// What its output does with a name `fields` does not know: refused (a
    /// 400, by default) or ignored.
    const UNKNOWN_FIELDS: UnknownFields = UnknownFields::Reject;
    /// Can objects be deleted (`DELETE /<path>/{id}`)?
    const DELETE: bool = false;
    /// The field its URLs name an object by, when it is not the key
    /// (`#[resource(lookup = slug)]`: `/articles/{slug}`, DRF's
    /// `lookup_field`).
    const LOOKUP: Option<&'static str> = None;
    /// The condition on that field: the object of `/articles/talc`. `None`
    /// without a lookup field: the URL holds the key.
    fn lookup(value: &str) -> Option<zeste_query::Cond> {
        let _ = value;
        None
    }
    /// The operations taken away (`#[resource(without(create))]`).
    const WITHOUT: Operations = Operations::NONE;
    /// The operations it answers: the reads, the writes when it has an
    /// input, `destroy` with [`DELETE`](Resource::DELETE), less
    /// [`WITHOUT`](Resource::WITHOUT). The others are 405s.
    const OPERATIONS: Operations =
        Operations::of(<Self::In as Input>::ENABLED, Self::DELETE).without(Self::WITHOUT);

    /// Who may run which action, in which mode; the first accepting rule
    /// wins. The built-in actions are `list`, `retrieve`, `create`,
    /// `update` (PUT), `partial_update` (PATCH) and `destroy`.
    fn rules() -> Vec<Rule<Self::Mode>>;

    /// The rows a request in this mode may see, before any filter. Every
    /// action reads through it: a list, a retrieve, the object a write or
    /// a detail action changes, and the object again after a write.
    /// [`action_is!`](crate::action_is) tells which, for a query that
    /// differs (a retrieve that shows more than the list).
    fn query(ctx: &Ctx, mode: Self::Mode) -> Query<Self::Model>;

    /// The fields a request in this mode may not read: they are left out
    /// even when asked for.
    fn hidden_fields(_mode: Self::Mode) -> &'static [&'static str] {
        &[]
    }

    /// Its searchable fields, for `?search=` (none: the list takes no search).
    fn search() -> Vec<SearchField> {
        Vec::new()
    }

    /// Its ordering names, for `?ordering=`, and its default ordering.
    fn ordering() -> Ordering {
        Ordering::none()
    }

    /// What a cursor makes of each ordering name's column: whether it holds
    /// its type. Written by the derive, for `zeste check` to say what a
    /// resource whose cursor is the application's default cannot follow
    /// (the derive refuses it for one that says `pagination = cursor`).
    #[doc(hidden)]
    fn cursor_held(_ctx: &Ctx) -> Vec<(&'static str, crate::ordering::probe::Held)> {
        Vec::new()
    }

    /// Its actions (`#[actions]`), in the order they were declared.
    fn actions() -> Vec<Action<Self>> {
        Vec::new()
    }

    /// What the resource's behaviours set before an insert
    /// ([`Behaviour`](crate::Behaviour)): written by the derive.
    fn behaviours_creating(
        _ctx: &Ctx,
        insert: Insert<Self::Model>,
    ) -> impl Future<Output = Result<Insert<Self::Model>, ApiError>> + Send {
        async move { Ok(insert) }
    }

    /// What they set before an update.
    fn behaviours_updating(
        _ctx: &Ctx,
        _current: &Self::Model,
        update: Update<Self::Model>,
    ) -> impl Future<Output = Result<Update<Self::Model>, ApiError>> + Send {
        async move { Ok(update) }
    }

    /// Their filters on a list, with their parameters read
    /// (`ctx.parameters::<B::Parameters>()`).
    fn behaviours_filter(query: Query<Self::Model>, _ctx: &Ctx) -> Query<Self::Model> {
        query
    }

    /// The structs of typed parameters it reads
    /// ([`parameters`](crate::parameters)): the derive's `parameters(..)`,
    /// its behaviours', its serializers'.
    fn parameters(set: &mut ParameterSet) {
        set.serializer::<Self::Out>();
    }

    /// Its export serializers (`#[resource(exports(ProducerXlsx))]`), the
    /// first the default: see [`export`](crate::export).
    fn exports() -> Vec<crate::export::ExportDef<Self::Out>> {
        Vec::new()
    }

    /// Options the plugins read (`#[resource(options(cache_ttl = 60))]`):
    /// the derive keeps them without knowing what they mean.
    fn options() -> &'static [(&'static str, OptionValue)] {
        &[]
    }

    /// Its nested forms (`nested(under = TrainResource, by = train_id)`):
    /// written by the derive.
    #[cfg(feature = "nested-routes")]
    fn nestings() -> Vec<crate::nesting::Nesting<Self>> {
        Vec::new()
    }

    /// Whether its own routes are served (`/wagons`) beside its nested
    /// forms: `false` when a `nested(.., flat = false)` or the
    /// resource's `flat = false` says so.
    #[cfg(feature = "nested-routes")]
    const FLAT: bool = true;
}

/// The rows a request in `mode` may see of `R`, before any filter:
/// [`Resource::query`], restricted, on a nested route, to the objects of
/// its parent. What every operation reads through; an action that reads
/// the resource's rows itself reads them so.
pub fn base_query<R: Resource>(ctx: &Ctx, mode: R::Mode) -> Query<R::Model> {
    let query = R::query(ctx, mode);
    #[cfg(feature = "nested-routes")]
    if let Some(within) = &ctx.within {
        return within.filter(query);
    }
    query
}

/// The value of a resource's option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionValue {
    /// A boolean: `name` alone, or `name = true`.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// Text.
    Str(&'static str),
}

impl OptionValue {
    /// Its value, when it is a boolean.
    pub fn as_bool(self) -> Option<bool> {
        match self {
            OptionValue::Bool(b) => Some(b),
            _ => None,
        }
    }

    /// Its value, when it is an integer.
    pub fn as_int(self) -> Option<i64> {
        match self {
            OptionValue::Int(i) => Some(i),
            _ => None,
        }
    }

    /// Its value, when it is text.
    pub fn as_str(self) -> Option<&'static str> {
        match self {
            OptionValue::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// The option `name` among `options`.
pub fn option(options: &[(&'static str, OptionValue)], name: &str) -> Option<OptionValue> {
    options.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// Does the resource answer `operation`? If not, a 405 with the methods its
/// path has. Asked after [`authorize`], as DRF checks the permissions before
/// it answers 405: a caller no rule admits gets a 401 or a 403, one a rule
/// admits (a rule without `actions(..)`) the 405.
pub fn answers<R: Resource>(operation: Operations) -> Result<(), ApiError> {
    if R::OPERATIONS.has(operation) {
        return Ok(());
    }
    Err(ApiError::MethodNotAllowed(
        R::OPERATIONS.allowed_beside(operation),
    ))
}

/// The mode this request gets for `action`: 401 for an anonymous request no
/// rule accepts, 403 for a signed-in one.
pub fn authorize<R: Resource>(ctx: &Ctx, action: &str) -> Result<R::Mode, ApiError> {
    authorized(&R::rules(), ctx, action)
}

/// The mode `rules` give this request for `action`: 401 for an anonymous
/// request no rule accepts, 403 for a signed-in one. A resource's and a
/// view's.
pub(crate) fn authorized<M: Copy>(
    rules: &[Rule<M>],
    ctx: &Ctx,
    action: &str,
) -> Result<M, ApiError> {
    match permissions::resolve(rules, ctx.user.as_ref(), action) {
        Some(mode) => Ok(mode),
        None if ctx.user.is_none() => Err(ApiError::Unauthorized),
        None => Err(ApiError::Forbidden),
    }
}

/// The field a resource's URLs name an object by (`#[resource(lookup =
/// slug)]`), held to be a text: a key, a slug, a code.
#[diagnostic::on_unimplemented(
    message = "`lookup = ..` names a text field (a slug, a code): this one is `{Self}`",
    label = "not a text"
)]
pub trait LookupText: Sized {
    /// `path = value`.
    fn equals<N: zeste_query::path::Nullity>(
        path: zeste_query::Path<Self, N>,
        value: &str,
    ) -> zeste_query::Cond;
}

impl LookupText for String {
    fn equals<N: zeste_query::path::Nullity>(
        path: zeste_query::Path<String, N>,
        value: &str,
    ) -> zeste_query::Cond {
        path.eq(value.to_owned())
    }
}

/// The condition of a lookup: `path`, a text column, equals the URL's
/// `value`.
pub fn lookup_text<T: LookupText, N: zeste_query::path::Nullity>(
    path: zeste_query::Path<T, N>,
    value: &str,
) -> zeste_query::Cond {
    T::equals(path, value)
}

/// What `zeste check` says of a resource's lookup field: a column that is
/// not unique (two objects could share a URL), or a name its table does
/// not have (a field renamed for its column).
pub(crate) fn lookup_problems<R: Resource>(tables: &[zeste_query::Table]) -> Vec<String> {
    let Some(field) = R::LOOKUP else {
        return Vec::new();
    };
    let table = <R::Model as zeste_query::Model>::TABLE;
    let Some(table) = tables.iter().find(|t| t.name == table) else {
        return Vec::new();
    };
    let alone = |columns: &[&str]| columns == [field];
    let unique = table
        .columns
        .iter()
        .any(|c| c.name == field && (c.unique || c.primary_key))
        || table.uniques.iter().any(|u| alone(u.columns))
        || table
            .indexes
            .iter()
            .any(|i| i.unique && i.condition.is_none() && alone(i.columns));
    match unique {
        true => Vec::new(),
        false => vec![format!(
            "/{}: `lookup = {field}` names an object by a column that is not unique: two objects \
             could share a URL (`#[column(unique)]`, or a `#[unique(on({field}))]`)",
            R::PATH
        )],
    }
}
