//! Filling a model's vectors: each row's text (a typed `Row` of the model
//! and its [`EmbedText`]), compared with what is stored, embedded again
//! when it is missing, its text changed, or it was made by another model.
//!
//! Two places a vector is kept, a [`Target`] each:
//!
//! - **inline**, in a column of the row (`#[embed(text = ArticleText,
//!   into = embedding, model = embedding_model)]`);
//! - **in a side table** of vectors, one row per source row and kind
//!   (`#[embed(into = Embedding, by = article_id, kind = Kind::Rich, text
//!   = RichText)]`, the table's columns told by `#[embeddings(..)]`).
//!
//! The rows are read in chunks of the model's key; what is stored for a
//! chunk is read in one statement, written back in one transaction.

use std::collections::HashMap;

use zeste::query::{Model, Query, ToValue, Value};

use super::{EmbedError, Embeddings};
use zeste::api::BoxFuture;
use zeste::db::types::Vector;
use zeste::db::{Db, Error};

/// The text of a row to embed: implemented on a `#[derive(Row)]` of the
/// model, which reads what the text is made of (its relations' columns
/// too) and the row's key.
pub trait EmbedText: Send {
    /// The model whose rows it reads.
    type Model: Model;
    /// The row's key.
    fn key(&self) -> Value;
    /// The text the vector is made from.
    fn text(&self) -> String;
}

/// Where a vector is kept: a table, the column that holds the source
/// row's key, the kind's column and value (a side table), and the
/// columns of the vector, of the model's name and of the text embedded.
#[derive(Debug, Clone)]
pub struct Target {
    /// The table: the model's own (inline), or the side table.
    pub table: &'static str,
    /// The column holding the source row's key: the model's key inline,
    /// the foreign key in a side table.
    pub key: &'static str,
    /// In a side table, the kind's column and this target's kind.
    pub kind: Option<(&'static str, Value)>,
    /// The vector's column.
    pub vector: &'static str,
    /// The column of the name of the model that made the vector.
    pub model: Option<&'static str>,
    /// The column of the text it was made from.
    pub text: Option<&'static str>,
    /// The vector as the column holds it (a `vector` or a `halfvec`).
    pub write: fn(Vector) -> Value,
}

/// What filling did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Filled {
    /// Rows read.
    pub read: usize,
    /// Vectors made and written.
    pub embedded: usize,
}

/// Why filling stopped.
#[derive(Debug)]
pub enum FillError {
    /// The database.
    Db(Error),
    /// The embedder.
    Embed(EmbedError),
}

impl std::fmt::Display for FillError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FillError::Db(e) => write!(f, "{e}"),
            FillError::Embed(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FillError {}

impl From<Error> for FillError {
    fn from(e: Error) -> Self {
        FillError::Db(e)
    }
}

impl From<EmbedError> for FillError {
    fn from(e: EmbedError) -> Self {
        FillError::Embed(e)
    }
}

/// One `#[embed(..)]` of a model: its name (`catalog_article.embedding`,
/// `classify_embedding.rich`), and what fills it.
#[derive(Clone)]
pub struct Filler {
    /// What the command and the job name it by.
    pub name: String,
    /// Fills it: `force` embeds every row again.
    pub run: for<'a> fn(&'a Db, &'a Embeddings, bool) -> BoxFuture<'a, Result<Filled, FillError>>,
}

/// A model's `#[embed(..)]`s, written by the derive.
pub trait Embedded {
    /// Its fillers, in the order of the attributes.
    fn fillers() -> Vec<Filler>;
}

/// Fills `target` from the rows of `query`, read as `S`.
pub async fn fill<M, S>(
    db: &Db,
    embeddings: &Embeddings,
    query: Query<M, S>,
    target: &Target,
    force: bool,
) -> Result<Filled, FillError>
where
    M: Model + zeste::query::Keyed,
    M::Raw: zeste::db::FromColumn,
    S: EmbedText<Model = M> + zeste::query::ChunkRow<M, Row = S> + zeste::db::FromRow,
{
    let mut filled = Filled::default();
    let mut chunks = db.chunks(&query, 500);
    while let Some(rows) = chunks.next().await? {
        filled.read += rows.len();
        let stored = stored(db, target, &rows).await?;
        let current = embeddings.model();
        let stale: Vec<&S> = rows
            .iter()
            .filter(|row| {
                force
                    || stored
                        .get(&key_text(&row.key()))
                        .is_none_or(|s| s.stale(*row, current))
            })
            .collect();
        if stale.is_empty() {
            continue;
        }
        let texts: Vec<String> = stale.iter().map(|row| row.text()).collect();
        let vectors = embeddings.embed(&texts).await?;
        write(db, target, current, &stale, texts, vectors).await?;
        filled.embedded += stale.len();
    }
    Ok(filled)
}

/// What is stored for a row: whether it has a vector, its model's name,
/// its text.
struct Stored {
    vector: bool,
    model: Option<String>,
    text: Option<String>,
}

impl Stored {
    fn stale<S: EmbedText>(&self, row: &S, current: &str) -> bool {
        !self.vector
            || self.model.as_ref().is_some_and(|m| m != current)
            || self.text.as_ref().is_some_and(|t| *t != row.text())
    }
}

/// A key as text: what the statements compare (`key::text`), whatever
/// its type.
fn key_text(key: &Value) -> String {
    match key {
        Value::Int(i) => i.to_string(),
        Value::Text(t) => t.clone(),
        Value::Uuid(u) => u.to_string(),
        other => format!("{other:?}"),
    }
}

fn quote(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

/// What `target` holds for the keys of `rows`, by key.
async fn stored<S: EmbedText>(
    db: &Db,
    target: &Target,
    rows: &[S],
) -> Result<HashMap<String, Stored>, Error> {
    let column =
        |c: Option<&str>| c.map_or("NULL::text".to_owned(), |c| format!("{}::text", quote(c)));
    let mut params = vec![Value::TextArray(
        rows.iter().map(|r| key_text(&r.key())).collect(),
    )];
    let kind = match &target.kind {
        Some((column, value)) => {
            params.push(value.clone());
            format!(" AND {} = $2", quote(column))
        }
        None => String::new(),
    };
    let sql = format!(
        "SELECT {key}::text, {vector} IS NOT NULL, {model}, {text} FROM {table} \
         WHERE {key}::text = ANY($1){kind}",
        key = quote(target.key),
        vector = quote(target.vector),
        model = column(target.model),
        text = column(target.text),
        table = quote(target.table),
    );
    let found: Vec<(String, bool, Option<String>, Option<String>)> =
        db.query_sql(&sql, &params).await?;
    Ok(found
        .into_iter()
        .map(|(key, vector, model, text)| {
            (
                key,
                Stored {
                    vector,
                    model,
                    text,
                },
            )
        })
        .collect())
}

/// Writes the vectors of `rows`, in one transaction.
async fn write<S: EmbedText>(
    db: &Db,
    target: &Target,
    model: &str,
    rows: &[&S],
    texts: Vec<String>,
    vectors: Vec<Vector>,
) -> Result<(), Error> {
    let tx = db.begin().await?;
    for ((row, text), vector) in rows.iter().zip(texts).zip(vectors) {
        let (key, vector) = (row.key(), (target.write)(vector));
        match &target.kind {
            None => update(tx.db(), target, model, key, text, vector).await?,
            Some((column, kind)) => {
                replace(
                    tx.db(),
                    target,
                    column,
                    kind.clone(),
                    model,
                    key,
                    text,
                    vector,
                )
                .await?
            }
        }
    }
    tx.commit().await
}

/// Inline: the row's own columns.
async fn update(
    db: &Db,
    target: &Target,
    model: &str,
    key: Value,
    text: String,
    vector: Value,
) -> Result<(), Error> {
    let mut sets = vec![format!("{} = $2", quote(target.vector))];
    let mut params = vec![Value::Text(key_text(&key)), vector];
    for (column, value) in [(target.model, model.to_owned()), (target.text, text)] {
        if let Some(column) = column {
            params.push(Value::Text(value));
            sets.push(format!("{} = ${}", quote(column), params.len()));
        }
    }
    let sql = format!(
        "UPDATE {} SET {} WHERE {}::text = $1",
        quote(target.table),
        sets.join(", "),
        quote(target.key)
    );
    db.execute_sql(&sql, &params).await.map(|_| ())
}

/// A side table: the row of this source and kind, replaced.
#[allow(clippy::too_many_arguments, reason = "one row's values, each a column")]
async fn replace(
    db: &Db,
    target: &Target,
    kind_column: &str,
    kind: Value,
    model: &str,
    key: Value,
    text: String,
    vector: Value,
) -> Result<(), Error> {
    let (table, key_column) = (quote(target.table), quote(target.key));
    let delete = format!(
        "DELETE FROM {table} WHERE {key_column}::text = $1 AND {} = $2",
        quote(kind_column)
    );
    db.execute_sql(&delete, &[Value::Text(key_text(&key)), kind.clone()])
        .await?;
    let mut columns = vec![key_column, quote(kind_column), quote(target.vector)];
    let mut params = vec![key, kind, vector];
    for (column, value) in [(target.model, model.to_owned()), (target.text, text)] {
        if let Some(column) = column {
            columns.push(quote(column));
            params.push(Value::Text(value));
        }
    }
    let places: Vec<String> = (1..=params.len()).map(|i| format!("${i}")).collect();
    let insert = format!(
        "INSERT INTO {table} ({}) VALUES ({})",
        columns.join(", "),
        places.join(", ")
    );
    db.execute_sql(&insert, &params).await.map(|_| ())
}

/// A column a vector is written in: a `Vector` or a `HalfVec` (in an
/// `Option` or not), the vector as it holds it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a vector column: `#[embed(..)]` writes in a `Vector` or a `HalfVec`",
    label = "the column the vectors are written in"
)]
pub trait VectorColumn {
    /// The vector as the column holds it.
    fn write(v: Vector) -> Value;
}

impl VectorColumn for Vector {
    fn write(v: Vector) -> Value {
        v.to_value()
    }
}

impl VectorColumn for zeste::db::types::HalfVec {
    fn write(v: Vector) -> Value {
        zeste::db::types::HalfVec::from(v).to_value()
    }
}

/// A side table of vectors, as `#[embeddings(..)]` declares it: its
/// columns of the kind, the vector, the model's name and the text.
pub trait EmbeddingStore: Model {
    /// The kind's column.
    const KIND: &'static str;
    /// The vector's column.
    const VECTOR: &'static str;
    /// The model's name's column.
    const MODEL: Option<&'static str>;
    /// The text's column.
    const TEXT: Option<&'static str>;
    /// The vector as its column holds it.
    fn write(v: Vector) -> Value;
}
