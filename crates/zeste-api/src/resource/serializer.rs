//! [`Serializer`]: an output shape for a model, its fields chosen per
//! request (`fields`, `omit`, `include`), what the `Serializer` derive
//! implements; [`FilterSet`]: the filters a list reads from the query
//! string, what the `FilterSet` derive implements (`()` for none).

use serde::Serialize;
use serde_json::Value;
use zeste_db::{FromPartialRow, FromRow};
use zeste_query::{Model, Query};

use crate::auth::Ctx;
use crate::error::ApiError;
use crate::fields::{FieldDef, FieldSet};
use crate::openapi::{Components, Parameter};
use crate::parameters::ParameterSet;
use crate::params::{Parser, QueryParams};

/// An output shape for a model, with on-demand fields.
///
/// The `Serializer` derive will emit the implementation: the field table,
/// the loading plan and the construction.
pub trait Serializer: Serialize + Sized + Send {
    /// The model whose rows it writes out.
    type Model: Model + FromRow + FromPartialRow + Send + Sync;
    /// What `load` fetched for a whole page.
    type Loaded: Send;

    /// Its fields, in their order.
    const FIELDS: &'static [FieldDef];
    /// The names that stand for other fields (`alias(..)`, `prefix(..)`):
    /// none by default.
    const ALIASES: &'static [crate::fields::Alias] = &[];
    /// The group slugs its fields' `readable(group(..))` name: what
    /// `dbcheck` compares with the groups there are.
    const GROUPS: &'static [&'static str] = &[];

    /// The columns of the model that `load` and `build` read for these
    /// fields: a list or a retrieve reads no other. `None`: every column.
    /// The derive gives the list; a serializer written by hand that reads
    /// the row freely keeps the default.
    fn columns(_fields: &FieldSet) -> Option<Vec<&'static str>> {
        None
    }

    /// The typed parameters its loaders read
    /// (`#[serializer(parameters(..))]`), and those of the serializers it
    /// nests: a resource reads them before an operation that serializes.
    fn parameters(_set: &mut ParameterSet) {}

    /// What the output looks like, for the OpenAPI document. The derive
    /// writes it from the fields.
    fn schema(_components: &mut Components) -> Value {
        serde_json::json!({ "type": "object" })
    }

    /// The tables the output is read from: its model's, and those of what
    /// it nests. A cache of its answers is made stale by a write to any.
    /// The derive adds the nested outputs' tables; a field computed by a
    /// query of its own must be added by hand.
    fn tables() -> Vec<&'static str> {
        vec![<Self::Model as Model>::TABLE]
    }

    /// The tables an answer of these fields reads: [`Serializer::tables`],
    /// and what the selected fields read besides (an annotation's
    /// relations, a computed field's `reads(..)`). `None` when a selected
    /// field's cannot be told: a cache does not keep such an answer.
    fn tables_for(fields: &crate::fields::FieldSet) -> Option<Vec<&'static str>> {
        let mut tables = Self::tables();
        for def in Self::FIELDS {
            if !fields.has(def.name) {
                continue;
            }
            if let Some(reads) = def.reads {
                tables.extend(reads()?);
            }
            if let Some(nested) = &def.nested {
                crate::fields::every_read((nested.fields)(), &mut tables)?;
            }
        }
        tables.sort_unstable();
        tables.dedup();
        Some(tables)
    }

    /// Batch-loads what the selected fields need for these rows: one query
    /// per relation, whatever the number of rows.
    ///
    /// Implementations write `async fn load`. The future must be `Send` so
    /// that multi-threaded servers (axum) can run it.
    fn load(
        ctx: &Ctx,
        rows: &[Self::Model],
        fields: &FieldSet,
    ) -> impl Future<Output = Result<Self::Loaded, ApiError>> + Send;

    /// Builds the output of one row, leaving unselected fields out.
    /// Takes what it needs out of `loaded`.
    fn build(row: Self::Model, loaded: &mut Self::Loaded, fields: &FieldSet) -> Self;
}

/// The filters of a resource: query parameters in, conditions out.
pub trait FilterSet<M>: Sized + Send {
    /// Every name it reads, aliases included: for the check that a
    /// resource has no name twice. The derive writes it; a filterset
    /// written by hand that leaves it empty is not checked.
    const NAMES: &'static [&'static str] = &[];
    /// Reads its filters from the query string; a wrong value is the
    /// parameter's error, said by the parser's `finish`.
    fn parse(parser: &mut Parser<'_>) -> Self;
    /// `params` are the filters' parameters: the request's, or a nested
    /// list's (`storages_details(is_admin=1)`); a filter can depend on
    /// another one (which fields are asked for, a period). `ctx` is the
    /// request: who asks, the action (`#[filter(method = f, ctx)]`).
    fn apply(self, query: Query<M>, params: &QueryParams, ctx: &Ctx) -> Query<M>;
    /// The parameters the filters read, for the OpenAPI document.
    fn parameters() -> Vec<Parameter> {
        Vec::new()
    }

    /// Says to a resource's [`ParameterSet`] that these are its filters
    /// (the derive: [`ParameterSet::filters`]), so that a serializer
    /// reading one of them (`ctx.parameters::<StationFilters>()`) adds
    /// nothing to the document. A filterset written by hand is not typed
    /// parameters: nothing to say.
    fn own_parameters(_set: &mut ParameterSet) {}
}

/// A resource without filters.
impl<M> FilterSet<M> for () {
    fn parse(_: &mut Parser<'_>) -> Self {}
    fn apply(self, query: Query<M>, _: &QueryParams, _: &Ctx) -> Query<M> {
        query
    }
}
