//! Input: from a JSON body to an insert or an update.
//!
//! An [`Input`] is the writable side of a resource: which fields a client
//! may send, how they are validated, and which columns they set. The
//! `Input` derive emits it from a struct of `Option` fields.
//!
//! Validation errors are collected per field and answered together, in the
//! shape DRF uses: `{"name": ["This field is required."]}`; a JSON
//! field's by key and index (`located.rs`): `{"stats": {"lines":
//! ["A valid integer is required."]}}`.

mod body;
#[doc(hidden)]
pub mod creation;
mod form_text;
mod located;

pub use body::body_as;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::marker::PhantomData;
use zeste_db::locks::Held as _;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use zeste_query::{Insert, Model, Update};

use crate::auth::Ctx;
use crate::dates::strict;
use crate::error::{ApiError, FieldErrors};

/// A field that holds the key of another object, or a list of such keys:
/// the object must exist.
#[derive(Debug, Clone, Copy)]
pub struct ForeignKey {
    /// The field's name in the body.
    pub field: &'static str,
    /// The table it points to.
    pub table: &'static str,
    /// That table's key.
    pub pk: &'static str,
    /// The key's SQL type: what a key sent as text is cast to.
    pub sql_type: &'static str,
    /// A list of keys (a many-to-many): in a form, its text is decoded
    /// into keys first (`"[1, 2]"`, `"1,2"`, a name sent twice).
    pub many: bool,
}

/// Fields whose values, taken together, no two objects may share.
#[derive(Debug, Clone)]
pub struct UniqueSet {
    /// The model's table.
    pub table: &'static str,
    /// Its key: the object changed is not counted against itself.
    pub pk: &'static str,
    /// Each field: its name in the body, and its column.
    pub fields: Vec<(&'static str, &'static str)>,
}

/// The ids a many-to-many field of an input sets (`#[input(m2m = HOP)]`):
/// the link table's rows of the object become these.
#[derive(Debug, Clone)]
pub struct Links {
    /// The model's hop to the targets (its `#[m2m(..)]`).
    pub hop: &'static zeste_query::meta::Hop,
    /// The keys of the targets, as the link table holds them: an array,
    /// each key once.
    pub ids: zeste_query::Value,
    /// The SQL type of the object's key (`bigint`, `uuid`).
    pub from_type: &'static str,
    /// The SQL type of an array of the targets' keys (`bigint[]`,
    /// `uuid[]`).
    pub to_array_type: &'static str,
}

/// The keys of an m2m field, as its link table holds them: of the hop's
/// targets (`Vec<ImageId>` for `LINE_IMAGES`), a compile error otherwise.
/// Any type of key; each key once, in the order sent.
pub fn link_ids<A: zeste_query::Keyed, B: zeste_query::Keyed>(
    hop: &'static zeste_query::Link<A, B>,
    ids: &[zeste_query::KeyOf<B>],
) -> Links {
    let mut seen = std::collections::HashSet::new();
    let ids: Vec<zeste_query::KeyOf<B>> = ids
        .iter()
        .filter(|id| seen.insert((*id).clone()))
        .cloned()
        .collect();
    Links {
        hop,
        ids: zeste_query::Key::array(ids),
        from_type: <zeste_query::RawKeyOf<A> as zeste_query::Key>::SQL_TYPE,
        to_array_type: <zeste_query::RawKeyOf<B> as zeste_query::Key>::SQL_ARRAY_TYPE,
    }
}

/// What a client sends to create or change an object: what the `Input`
/// derive implements, reading the body field by field (every error
/// collected) and writing the model's columns.
pub trait Input: Sized + Send + Sync {
    /// The model it creates and changes.
    type Model: Model;

    /// `false` for a resource that cannot be written.
    const ENABLED: bool = true;

    /// Each field by its name in the body, and the column it writes
    /// (`("station", "station_id")`): written by the derive.
    const COLUMNS: &'static [(&'static str, &'static str)] = &[];

    /// The fields `#[zeste::input]` generated from the model's columns, by
    /// their column, each with the sentence a resource refuses it with
    /// when one of its behaviours writes that column.
    #[doc(hidden)]
    const GENERATED: &'static [(&'static str, &'static str)] = &[];

    /// The fields that point to another object.
    fn foreign_keys() -> Vec<ForeignKey> {
        Vec::new()
    }

    /// The fields of a key sent with its model's prefix: its name, the
    /// prefix, and whether the key is an integer.
    fn prefixed() -> Vec<(&'static str, &'static str, bool)> {
        Vec::new()
    }

    /// The sets of fields that must be unique together
    /// (`#[input(unique(a, b))]`).
    fn unique_sets() -> Vec<UniqueSet> {
        Vec::new()
    }

    /// What a body looks like, for the OpenAPI document. The derive writes
    /// it from the fields.
    fn schema(_components: &mut crate::openapi::Components) -> Value {
        serde_json::json!({ "type": "object" })
    }

    /// Reads and validates a body. With `partial` (PATCH) a missing field is
    /// simply not changed; without it, a missing required field is an error.
    fn parse(body: &Value, partial: bool) -> Result<Self, ApiError>;

    /// The insert that creates the object.
    fn insert(&self) -> Insert<Self::Model>;

    /// The update that sets the fields that were sent; the caller adds the
    /// filter. It may set nothing.
    fn update(&self) -> Update<Self::Model>;

    /// The many-to-many fields that were sent: written after the row, in
    /// its transaction ([`write_links`]).
    fn links(&self) -> Vec<Links> {
        Vec::new()
    }
}

/// Makes the object `id`'s links what each of `links` says: the rows of
/// the link table that are not among its ids deleted, the missing ones
/// added. DRF's `ManyRelatedField` `set()`.
pub async fn write_links(
    ctx: &Ctx,
    id: zeste_query::Value,
    links: Vec<Links>,
) -> Result<(), ApiError> {
    for set in links {
        let zeste_query::meta::HopKind::M2m {
            through,
            through_from,
            through_to,
        } = set.hop.kind
        else {
            continue;
        };
        let (from_type, to_array) = (set.from_type, set.to_array_type);
        let params = [id.clone(), set.ids];
        ctx.db
            .execute_sql(
                &format!(
                    "DELETE FROM \"{through}\" WHERE \"{through_from}\" = $1 \
                     AND NOT (\"{through_to}\" = ANY(CAST($2 AS {to_array})))"
                ),
                &params,
            )
            .await
            .map_err(crate::resource::write_error)?;
        ctx.db
            .execute_sql(
                &format!(
                    "INSERT INTO \"{through}\" (\"{through_from}\", \"{through_to}\") \
                     SELECT CAST($1 AS {from_type}), target FROM unnest(CAST($2 AS {to_array})) AS target \
                     WHERE NOT EXISTS (SELECT 1 FROM \"{through}\" \
                     WHERE \"{through_from}\" = $1 AND \"{through_to}\" = target)"
                ),
                &params,
            )
            .await
            .map_err(crate::resource::write_error)?;
        ctx.db.wrote(through);
    }
    Ok(())
}

/// Would the object `current` (none for a creation), written with this
/// body, have the same values as another one for the fields of `set`?
///
/// As SQL's own unique constraints, and DRF's validators: a null value is
/// equal to nothing, so a set with one is not checked. A field the body
/// does not send keeps the object's value; for a creation its value is
/// not known here, and the set is left to the database's constraint.
async fn taken(
    ctx: &Ctx,
    set: &UniqueSet,
    body: &Value,
    current: Option<zeste_query::Value>,
) -> Result<bool, ApiError> {
    let quoted = |name: &str| format!("\"{}\"", name.replace('"', ""));
    let table = quoted(set.table);
    let mut conditions = Vec::new();
    let mut params = Vec::new();
    let mut sent = false;
    for (field, column) in &set.fields {
        let value = match body.get(field) {
            Some(Value::String(text)) => zeste_query::Value::Text(text.trim().to_owned()),
            Some(Value::Bool(flag)) => zeste_query::Value::Bool(*flag),
            Some(Value::Number(number)) => match number.as_i64() {
                Some(whole) => zeste_query::Value::Int(whole),
                None => return Ok(false),
            },
            Some(_) => return Ok(false),
            None if current.is_some() => {
                conditions.push(format!("o.{c} = cur.{c}", c = quoted(column)));
                continue;
            }
            None => return Ok(false),
        };
        sent = true;
        params.push(value);
        conditions.push(format!("o.{} = ${}", quoted(column), params.len()));
    }
    // Nothing of the set changes: it is as unique as it was.
    if !sent {
        return Ok(false);
    }
    let mut from = format!("{table} AS o");
    if let Some(id) = current {
        params.push(id);
        from.push_str(&format!(", {table} AS cur"));
        let pk = quoted(set.pk);
        conditions.push(format!(
            "cur.{pk} = ${} AND o.{pk} <> cur.{pk}",
            params.len()
        ));
    }
    let sql = format!(
        "SELECT 1::bigint FROM {from} WHERE {} LIMIT 1",
        conditions.join(" AND ")
    );
    let found: Vec<(i64,)> = ctx.db.query_sql(&sql, &params).await?;
    Ok(!found.is_empty())
}

/// Reads a body, and checks what only the database can tell: that the
/// objects it points to exist, and, once everything else is right, that
/// the values that must be unique are. `current` is the object changed,
/// none for a creation. The errors are answered together.
pub async fn read<I: Input>(
    ctx: &Ctx,
    body: &Value,
    partial: bool,
    current: Option<zeste_query::Value>,
) -> Result<I, ApiError> {
    // A form's many-to-many keys decoded once: the input reads them and
    // the database is asked about them, never about the text sent.
    let decoded;
    let body = match ctx.form {
        true => {
            decoded = form_text::decoded_keys(body, &I::foreign_keys());
            &decoded
        }
        false => body,
    };
    let (unprefixed, key_errors) = unprefixed::<I>(body);
    let body = &unprefixed;
    let (parsed, uploads) = crate::files::reading(ctx.form, || I::parse(body, partial));
    let (input, mut errors) = match parsed {
        Ok(input) => (Some(input), FieldErrors::new()),
        Err(ApiError::Validation(errors)) => (None, errors),
        Err(e) => return Err(e),
    };
    errors.extend(key_errors.into());
    for key in I::foreign_keys() {
        if errors.contains_key(key.field) {
            continue;
        }
        if let Some(missing) = missing_key(ctx, &key, body).await? {
            let value = missing.to_string();
            errors.add(key.field, crate::Msg::NoSuchKey { value });
        }
    }
    if errors.is_empty() {
        unique_errors::<I>(ctx, body, current, &mut errors).await?;
    }
    match input {
        Some(input) if errors.is_empty() => {
            // The files the write names are stored before it.
            crate::files::store(ctx, &uploads).await?;
            ctx.uploads.held().extend(uploads);
            Ok(input)
        }
        _ => Err(ApiError::Validation(errors)),
    }
}

/// The body with its keys sent with their prefix read without it; one
/// without it, or with another, is its field's error.
fn unprefixed<I: Input>(body: &Value) -> (Value, BTreeMap<String, Vec<crate::Message>>) {
    let mut unprefixed = body.clone();
    let mut key_errors: BTreeMap<String, Vec<crate::Message>> = BTreeMap::new();
    if let Value::Object(fields) = &mut unprefixed {
        for (field, prefix, integer) in I::prefixed() {
            let Some(sent) = fields.get(field) else {
                continue;
            };
            match crate::keys::unprefixed(prefix, sent, integer) {
                Ok(key) => {
                    fields.insert(field.to_owned(), key);
                }
                Err(message) => {
                    fields.remove(field);
                    key_errors.insert(field.to_owned(), vec![message]);
                }
            }
        }
    }
    (unprefixed, key_errors)
}

/// The first key the body sends for `key` that names no row of its table.
async fn missing_key(
    ctx: &Ctx,
    key: &ForeignKey,
    body: &Value,
) -> Result<Option<String>, ApiError> {
    let sent: Vec<&Value> = match body.get(key.field) {
        Some(Value::Array(ids)) => ids.iter().collect(),
        Some(id) => vec![id],
        None => Vec::new(),
    };
    // A key that is not a number (a uuid, a text) is sent as text and
    // cast to the key's type: the column's index is used.
    let texts: Vec<String> = sent
        .iter()
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect();
    if !texts.is_empty() {
        let sql = format!(
            "SELECT CAST(\"{pk}\" AS text) FROM \"{table}\" \
             WHERE \"{pk}\" = ANY(CAST(CAST($1 AS text[]) AS {ty}[]))",
            pk = key.pk,
            table = key.table,
            ty = key.sql_type
        );
        let found: Vec<(String,)> = ctx
            .db
            .query_sql(&sql, &[zeste_query::Value::TextArray(texts.clone())])
            .await?;
        return Ok(texts
            .into_iter()
            .find(|id| !found.iter().any(|f| &f.0 == id)));
    }
    let ids: Vec<i64> = sent.iter().filter_map(|id| id.as_i64()).collect();
    if ids.is_empty() {
        return Ok(None);
    }
    let sql = format!(
        "SELECT CAST(\"{pk}\" AS bigint) FROM \"{table}\" WHERE \"{pk}\" = ANY($1)",
        pk = key.pk,
        table = key.table
    );
    let found: Vec<(i64,)> = ctx
        .db
        .query_sql(&sql, &[zeste_query::Value::IntArray(ids.clone())])
        .await?;
    Ok(ids
        .iter()
        .find(|id| !found.iter().any(|f| f.0 == **id))
        .map(i64::to_string))
}

/// The errors of the unique sets of `I` the body would break: a value
/// another row has (its field's error), or a set of values (the whole's).
async fn unique_errors<I: Input>(
    ctx: &Ctx,
    body: &Value,
    current: Option<zeste_query::Value>,
    errors: &mut FieldErrors,
) -> Result<(), ApiError> {
    for set in I::unique_sets() {
        if !taken(ctx, &set, body, current.clone()).await? {
            continue;
        }
        match set.fields.as_slice() {
            [(field, _)] => errors.add(field, crate::Msg::Unique),
            fields => {
                let names: Vec<&str> = fields.iter().map(|(field, _)| *field).collect();
                let fields = names.join(", ");
                errors.add("non_field_errors", crate::Msg::UniqueSet { fields })
            }
        };
    }
    Ok(())
}

/// The input of a read-only resource: every write is refused.
pub struct NoInput<M>(PhantomData<fn() -> M>);

impl<M: Model> Input for NoInput<M> {
    type Model = M;
    const ENABLED: bool = false;

    fn parse(_: &Value, _: bool) -> Result<Self, ApiError> {
        Err(ApiError::MethodNotAllowed(Vec::new()))
    }

    fn insert(&self) -> Insert<M> {
        Insert::new()
    }

    fn update(&self) -> Update<M> {
        Update::new()
    }
}

/// What a client is told of a value that did not read: what the type
/// says for the client ([`zeste_query::FOR_THE_CLIENT`]: a geometry's "a
/// ring has four positions or more…"), the format of a date, or "Invalid
/// value.".
fn invalid(error: &serde_json::Error) -> crate::Message {
    let message = error.to_string();
    if let Some(date) = crate::dates::refused(&message) {
        return date.into();
    }
    // The type's own sentence (a geometry's), in English: zeste-query's.
    match located::for_the_client(&message) {
        Some(said) => said.into(),
        None => crate::Msg::Invalid.into(),
    }
}

/// Reads the fields of a JSON object, collecting the errors.
pub struct Reader<'a> {
    body: &'a Map<String, Value>,
    partial: bool,
    errors: FieldErrors,
}

impl<'a> Reader<'a> {
    /// A reader of `body`, which must be an object; `partial`: a PATCH's, in
    /// which a missing field is no error.
    pub fn new(body: &'a Value, partial: bool) -> Result<Self, ApiError> {
        let body = body
            .as_object()
            .ok_or_else(|| ApiError::BadRequest(crate::Msg::JsonObject.into()))?;
        Ok(Reader {
            body,
            partial,
            errors: FieldErrors::new(),
        })
    }

    /// Adds an error to `field`'s.
    pub fn error(&mut self, field: &str, message: impl Into<crate::Message>) {
        self.errors.add(field, message);
    }

    /// `value` read as a `T`; a mistake is the field's error, or, inside
    /// a JSON field's value, the error of its key or index.
    fn convert<T: DeserializeOwned>(&mut self, field: &str, value: &Value) -> Option<T> {
        let error = match strict::located::<T>(value) {
            Ok(value) => return Some(value),
            Err(error) => error,
        };
        // A form's values are text: `12` for a number, `true` for a
        // boolean; a name sent several times, a list of texts.
        if crate::files::is_form()
            && let Some(read) = form_text::read(value)
        {
            return read.map_err(|message| self.error(field, message)).ok();
        }
        match located::located(&error).filter(|_| located::in_json::<T>()) {
            Some((path, message)) => {
                let path: Vec<String> = std::iter::once(field.to_owned()).chain(path).collect();
                self.errors.add_at(&path, message);
            }
            None => self.error(field, invalid(error.inner())),
        }
        None
    }

    /// A JSON field's value held to the limits of its type
    /// (`#[schema(max_length = 254)]`): a mistake is at its key. Nothing is
    /// said of a field already refused.
    pub fn limits<T: crate::openapi::JsonSchema>(&mut self, field: &str) {
        if !located::in_json::<T>() || self.errors.has(field) {
            return;
        }
        if let Some(value) = self.body.get(field) {
            crate::openapi::Mistakes::of::<T>(value).add_to(&mut self.errors, Some(field));
        }
    }

    /// A list's texts held to `format`, each mistake at its index.
    pub fn format(&mut self, field: &str, format: crate::openapi::Format) {
        if self.errors.has(field) {
            return;
        }
        if let Some(value) = self.body.get(field) {
            let limits = crate::openapi::Limits {
                format: Some(format),
                ..crate::openapi::Limits::NONE
            };
            let mut mistakes = crate::openapi::Mistakes::default();
            mistakes.limits(value, &limits);
            mistakes.add_to(&mut self.errors, Some(field));
        }
    }

    /// A field that cannot be null. `None`: not sent, or sent wrong (the
    /// error is recorded).
    pub fn field<T: DeserializeOwned>(&mut self, field: &str, required: bool) -> Option<T> {
        let empty = |value: &Value| {
            value.as_str() == Some("")
                && crate::files::is_form()
                && strict::from_value::<T>(&Value::String(String::new())).is_err()
        };
        // An empty input of a form is not sent, unless the field is text.
        let body = self.body;
        match body.get(field).filter(|value| !empty(value)) {
            None => {
                if required && !self.partial {
                    self.error(field, crate::Msg::Required);
                }
                None
            }
            Some(Value::Null) => {
                self.error(field, crate::Msg::NotNull);
                None
            }
            Some(value) => self.convert(field, value),
        }
    }

    /// A field that can be null: `Some(None)` when it is sent as null.
    pub fn nullable<T: DeserializeOwned>(&mut self, field: &str) -> Option<Option<T>> {
        match self.body.get(field) {
            None => None,
            Some(Value::Null) => Some(None),
            // A form has no other way to say null than an empty text.
            Some(Value::String(text)) if text.is_empty() && crate::files::is_form() => Some(None),
            Some(value) => self.convert(field, value).map(Some),
        }
    }

    /// The errors, together: a 400 with each field's.
    pub fn finish(self) -> Result<(), ApiError> {
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(ApiError::Validation(self.errors))
        }
    }
}
