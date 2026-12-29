//! Building nested serializers for a whole page: the nested rows are loaded
//! once, their own on-demand fields are batch-loaded once, then each is
//! built. Used by the code `#[derive(Serializer)]` emits.

use std::collections::HashMap;

use std::marker::PhantomData;

use zeste_db::{FromColumn, Row};
use zeste_query::{Model, NotNull, Path, Prefix, Query, SelectItem, Typed};

use crate::auth::Ctx;
use crate::error::ApiError;
use crate::fields::FieldSet;
use crate::ordering::{ORDERING_PARAM, Ordering};
use crate::params::{Parser, QueryParams};
use crate::resource::{FilterSet, Serializer};
use crate::search::{SEARCH_PARAM, SearchField};

/// The key of a relation as read from a row: a foreign key column, nullable
/// or not.
pub trait Key {
    /// The key's own type: an integer, a uuid, a text.
    type Of: zeste_query::Key + Ord;
    /// The key, `None` for a null.
    fn key(&self) -> Option<Self::Of>;
}

macro_rules! row_key {
    ($($ty:ty),*) => {$(
        impl Key for $ty {
            type Of = $ty;
            fn key(&self) -> Option<$ty> {
                Some(self.clone())
            }
        }
        impl Key for Option<$ty> {
            type Of = $ty;
            fn key(&self) -> Option<$ty> {
                self.clone()
            }
        }
    )*};
}
row_key!(i16, i32, i64, String, zeste_query::uuid::Uuid);

impl<M: zeste_query::KeyTag + 'static> Key for zeste_db::Id<M>
where
    M::Raw: Ord,
{
    type Of = zeste_db::Id<M>;
    fn key(&self) -> Option<Self::Of> {
        Some(self.clone())
    }
}
impl<M: zeste_query::KeyTag + 'static> Key for Option<zeste_db::Id<M>>
where
    M::Raw: Ord,
{
    type Of = zeste_db::Id<M>;
    fn key(&self) -> Option<Self::Of> {
        self.clone()
    }
}

/// The keys a loader reads by the column `by`: of its type. What the
/// derives write, so that the keys' type is the column's.
pub fn keys_of<K, N>(_by: &zeste_query::Path<K, N>, keys: Vec<K>) -> Vec<K> {
    keys
}

/// A key read from a row, as the key of the model it points to: itself,
/// or a raw key (a key declared by its table's name, which the code does
/// not type) taken as the target's. A key typed by another model is not.
pub trait IntoKey<K> {
    /// The key, as the target's.
    fn into_key(self) -> K;
}

impl<K: zeste_query::Key> IntoKey<K> for K {
    fn into_key(self) -> K {
        self
    }
}

macro_rules! raw_into_key {
    ($($raw:ty),*) => {$(
        impl<M: zeste_query::KeyTag<Raw = $raw> + 'static> IntoKey<zeste_db::Id<M>> for $raw {
            fn into_key(self) -> zeste_db::Id<M> {
                zeste_db::Id::new(self)
            }
        }
    )*};
}
raw_into_key!(i16, i32, i64, String, zeste_query::uuid::Uuid);

macro_rules! typed_into_raw {
    ($($raw:ty),*) => {$(
        impl<M: zeste_query::KeyTag<Raw = $raw> + 'static> IntoKey<$raw> for zeste_db::Id<M> {
            fn into_key(self) -> $raw {
                self.into_raw()
            }
        }
    )*};
}
typed_into_raw!(i16, i32, i64, String, zeste_query::uuid::Uuid);

/// The names a nested list's parentheses take: its filterset's parameters,
/// and `ordering` and `search` when it takes them.
pub fn filter_names<M, F: FilterSet<M>>(ordering: bool, search: bool) -> Vec<String> {
    let mut names: Vec<String> = F::parameters().into_iter().map(|p| p.name).collect();
    if ordering {
        names.push(ORDERING_PARAM.to_owned());
    }
    if search {
        names.push(SEARCH_PARAM.to_owned());
    }
    names
}

/// Reads a nested list's filters as its load will: a wrong value is an
/// error before anything is read.
pub fn check_filters<M, F: FilterSet<M>>(params: &QueryParams) -> Result<(), ApiError> {
    let mut parser = Parser::new(params);
    let _ = F::parse(&mut parser);
    parser.finish()
}

/// A nested list's query with the request's filters, ordering and search:
/// they narrow the base query; a client's ordering replaces the derive's.
pub fn filtered<M: Model, F: FilterSet<M>>(
    ctx: &Ctx,
    mut query: Query<M>,
    params: Option<&QueryParams>,
    ordering: Option<fn() -> Ordering>,
    search: Option<fn() -> Vec<SearchField>>,
) -> Result<Query<M>, ApiError> {
    let Some(params) = params else {
        return Ok(query);
    };
    let mut parser = Parser::new(params);
    let filters = F::parse(&mut parser);
    parser.finish()?;
    query = filters.apply(query, params, ctx);
    if let Some(search) = search
        && let Some(cond) = crate::search::condition(&search(), params)
    {
        query = query.filter(cond);
    }
    if let Some(ordering) = ordering {
        let order = ordering().requested(&ctx.with_params(params));
        if !order.is_empty() {
            query = query.reorder(order);
        }
    }
    Ok(query)
}

/// Serializes rows loaded by key (a foreign key target): one output per key.
pub async fn build_one<S: Serializer, K: std::hash::Hash + Eq>(
    ctx: &Ctx,
    rows: HashMap<K, S::Model>,
    fields: &FieldSet,
) -> Result<HashMap<K, S>, ApiError> {
    let (keys, rows): (Vec<K>, Vec<S::Model>) = rows.into_iter().unzip();
    let mut loaded = S::load(ctx, &rows, fields).await?;
    Ok(keys
        .into_iter()
        .zip(rows)
        .map(|(key, row)| (key, S::build(row, &mut loaded, fields)))
        .collect())
}

/// Serializes rows loaded in groups (a reverse or m2m relation): the outputs
/// of each group, in the order the rows were loaded.
pub async fn build_many<S: Serializer, K: std::hash::Hash + Eq>(
    ctx: &Ctx,
    groups: HashMap<K, Vec<S::Model>>,
    fields: &FieldSet,
) -> Result<HashMap<K, Vec<S>>, ApiError> {
    let mut sizes = Vec::with_capacity(groups.len());
    let mut rows = Vec::new();
    for (key, group) in groups {
        sizes.push((key, group.len()));
        rows.extend(group);
    }
    // One load for the rows of every group together.
    let mut loaded = S::load(ctx, &rows, fields).await?;
    let mut built = rows
        .into_iter()
        .map(|row| S::build(row, &mut loaded, fields));
    Ok(sizes
        .into_iter()
        .map(|(key, size)| (key, built.by_ref().take(size).collect()))
        .collect())
}

/// What an annotated field can be declared with: an expression, or one that
/// only exists for some requests.
pub trait IntoAnnotation<V> {
    /// The expression, `None` when this request has none (the field is then
    /// not selected).
    fn into_annotation(self) -> Option<Typed<V>>;
}

/// A type that reads what an expression of type `T` gives: what an
/// annotated field holds, for its expression. A `COUNT` is read by an
/// `i64`, not by an `i32`, which answered a 500 when a row came.
///
/// The field's own `Option` is the selection's (asked for or not); what
/// it holds is a `T`, or an `Option<T>` to send a null as one. A function
/// given by `with = …` takes either, and gives what the field holds.
#[diagnostic::on_unimplemented(
    message = "an annotated field cannot read a `{T}` as a `{Self}`",
    label = "this expression gives a `{T}`",
    note = "the field is an `Option<{T}>`, or an `Option<Option<{T}>>` when a null is to be sent \
            as one; for another type, `with = function` converts what is read"
)]
pub trait ReadAs<T, N = NotNull> {}

impl<T> ReadAs<T, NotNull> for T {}
impl<T, N> ReadAs<T, N> for Option<T> {}

// The value is read as the field's type `V`, which reads the expression's.
impl<T, N, V: ReadAs<T, N>> IntoAnnotation<V> for Typed<T, N> {
    fn into_annotation(self) -> Option<Typed<V>> {
        Some(Typed::new(self.into_expr()))
    }
}

impl<T, N, V: ReadAs<T, N>> IntoAnnotation<V> for Path<T, N> {
    fn into_annotation(self) -> Option<Typed<V>> {
        Some(Typed::new(self.into_expr()))
    }
}

/// An annotation's expression, whatever it is read as: for what is asked
/// of the expression itself (the tables it reads).
pub trait AnnotationExpr {
    /// The expression, `None` when it depends on a request.
    fn annotation_expr(self) -> Option<zeste_query::Expr>;
}

impl<T, N> AnnotationExpr for Typed<T, N> {
    fn annotation_expr(self) -> Option<zeste_query::Expr> {
        Some(self.into_expr())
    }
}

impl<T, N> AnnotationExpr for Path<T, N> {
    fn annotation_expr(self) -> Option<zeste_query::Expr> {
        Some(self.into_expr())
    }
}

impl<A: AnnotationExpr> AnnotationExpr for Option<A> {
    fn annotation_expr(self) -> Option<zeste_query::Expr> {
        self.and_then(AnnotationExpr::annotation_expr)
    }
}

impl<V, A: IntoAnnotation<V>> IntoAnnotation<V> for Option<A> {
    fn into_annotation(self) -> Option<Typed<V>> {
        self.and_then(IntoAnnotation::into_annotation)
    }
}

/// The annotated fields a request asks for, read together: one query for
/// the page whatever their number. Used by the code `#[derive(Serializer)]`
/// emits.
pub struct Annotations<M> {
    exprs: Vec<SelectItem>,
    _m: PhantomData<fn() -> M>,
}

/// Where the values of one annotated field are in what was read.
pub struct Slot<V> {
    column: usize,
    _v: PhantomData<fn() -> V>,
}

impl<M: Model> Default for Annotations<M> {
    fn default() -> Self {
        Annotations {
            exprs: Vec::new(),
            _m: PhantomData,
        }
    }
}

impl<M: Model> Annotations<M> {
    /// No annotation yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an expression, read as a `V`.
    pub fn push<V>(&mut self, expr: Typed<V>) -> Slot<V> {
        self.exprs.push(expr.into());
        Slot {
            // After the primary key.
            column: self.exprs.len(),
            _v: PhantomData,
        }
    }

    /// Reads the expressions for these rows of `M`: `SELECT pk, <expr>, … WHERE
    /// pk IN (…)`. No query when there is no expression.
    pub async fn load<K: zeste_query::Key>(
        self,
        ctx: &Ctx,
        keys: Vec<K>,
    ) -> Result<Annotated<K>, ApiError> {
        let mut rows = Vec::new();
        if self.exprs.is_empty() {
            return Ok(Annotated {
                rows,
                _k: PhantomData,
            });
        }
        let pk = || Prefix::root::<M>().col::<K>(M::PK);
        for chunk in keys.chunks(CHUNK) {
            let mut columns: Vec<SelectItem> = vec![pk().into()];
            columns.extend(self.exprs.iter().cloned());
            let select = Query::<M>::all()
                .filter(pk().in_(chunk.iter().cloned()))
                .select(columns)
                .into_select();
            rows.extend(ctx.db.rows::<Row>(&select).await?);
        }
        Ok(Annotated {
            rows,
            _k: PhantomData,
        })
    }
}

/// The annotated values of a page, as read, by key `K`.
pub struct Annotated<K> {
    rows: Vec<Row>,
    _k: PhantomData<fn() -> K>,
}

impl<K: zeste_query::Key + FromColumn> Annotated<K> {
    /// The values of one field, by primary key.
    pub fn column<V: FromColumn>(&self, slot: &Slot<V>) -> Result<HashMap<K, V>, ApiError> {
        let mut out = HashMap::with_capacity(self.rows.len());
        for row in &self.rows {
            out.insert(zeste_db::get(row, 0)?, zeste_db::get(row, slot.column)?);
        }
        Ok(out)
    }
}

/// Number of rows per query: far below the parameter limit.
const CHUNK: usize = 10_000;
