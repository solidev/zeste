//! An export sent as its rows come: a list of any size in CSV.
//!
//! The list's rows are read by a cursor ([`list_streamed`]), by batches of
//! [`BATCH`]: each batch serialized (its loaders run), made a sheet, and
//! written by the format's [`StreamWriter`]. The first batch is read before
//! the answer starts, so that an error there is an error's answer; an error
//! later ends the body early (the client sees a file cut short, the log
//! says why).

use std::sync::Arc;

use serde_json::Value;

use super::{ExportDef, Format, Part, Sheet, StreamWriter, build, every_field_of, field_keys};
use crate::auth::Ctx;
use crate::call::{Answer, Bytes};
use crate::error::ApiError;
use crate::fields::FieldSet;
use crate::params::QueryParams;
use crate::resource::{self, Resource, Serializer};

/// The rows of a batch: serialized, then written, before the next.
const BATCH: usize = 1_000;

/// Can this export be streamed? A format that writes as its rows come, a
/// list (not one object), and no columns made from the rows (`Columns`:
/// they are known once every row is read).
pub(crate) fn streamable<O>(
    format: &dyn Format,
    id: Option<&str>,
    def: Option<&ExportDef<O>>,
) -> bool {
    let made_from_rows = def.is_some_and(|def| {
        def.parts
            .iter()
            .any(|part| matches!(part, Part::Columns(_)))
    });
    format.stream().is_some() && id.is_none() && !made_from_rows
}

/// What a streamed export carries from one batch to the next.
struct Export<R: Resource> {
    listed: resource::Streamed<R::Model>,
    /// The fields an export serializer's columns are left out by.
    asked: FieldSet,
    def: Option<ExportDef<R::Out>>,
    writer: Box<dyn StreamWriter>,
    /// Without an export serializer, the columns: the first batch's keys.
    keys: Option<Vec<String>>,
    started: bool,
    ended: bool,
}

/// The export of `R`'s list, streamed: `def` its export serializer, if
/// any, `format` one whose [`Format::stream`] gives a writer.
pub(crate) async fn streamed<R: Resource>(
    ctx: &Ctx,
    params: &QueryParams,
    def: Option<ExportDef<R::Out>>,
    format: Arc<dyn Format>,
) -> Result<Answer, ApiError> {
    let writer = format
        .stream()
        .ok_or_else(|| ApiError::Internal("a format without a stream".to_owned()))?;
    let asked = FieldSet::from_params(
        <R::Out as Serializer>::FIELDS,
        <R::Out as Serializer>::ALIASES,
        params,
        R::UNKNOWN_FIELDS,
        ctx.user.as_ref(),
    )?;
    let listed = resource::list_streamed::<R>(ctx, params).await?;
    let mut export = Export::<R> {
        listed,
        asked,
        def,
        writer,
        keys: None,
        started: false,
        ended: false,
    };
    // The first batch now: its error is an error's answer.
    let first = export.step().await?;
    let pieces =
        futures_util::stream::unfold((Some(first), export), |(first, mut export)| async move {
            if let Some(bytes) = first {
                return Some((Ok(Bytes::from(bytes)), (None, export)));
            }
            if export.ended {
                return None;
            }
            let piece = export.step().await.map(Bytes::from).map_err(|error| {
                export.ended = true;
                std::io::Error::other(error.to_string())
            });
            Some((piece, (None, export)))
        });
    let mut answer = Answer::streamed(200, format.content_type(), pieces);
    let name = format!(
        "{}-{}",
        R::PATH,
        jiff::Timestamp::now().strftime("%Y-%m-%d")
    );
    answer.set_header(
        "content-disposition",
        format!("attachment; filename=\"{name}.{}\"", format.extension()),
    );
    Ok(answer)
}

impl<R: Resource> Export<R> {
    /// The bytes of the next batch (the header before the first), or of
    /// the end once every row was sent.
    async fn step(&mut self) -> Result<Vec<u8>, ApiError> {
        let batch = self.listed.rows.batch(BATCH).await?;
        let mut bytes = Vec::new();
        let last = batch.is_none();
        // No row at all: the header of an empty sheet.
        if batch.is_some() || !self.started {
            let sheet = self.sheet(batch.unwrap_or_default()).await?;
            if !self.started {
                bytes.extend(self.writer.header(&sheet.columns));
            }
            bytes.extend(self.writer.rows(&sheet.rows));
        }
        self.started = true;
        if last {
            self.ended = true;
            bytes.extend(self.writer.end());
        }
        Ok(bytes)
    }

    /// The sheet of a batch's rows.
    async fn sheet(&mut self, rows: Vec<R::Model>) -> Result<Sheet, ApiError> {
        let ctx = &self.listed.ctx;
        let rows = resource::serialize::<R::Out>(ctx, rows, &self.listed.fields).await?;
        let (rows, json) = json_of(ctx, rows).await?;
        Ok(match &self.def {
            Some(def) => build(def, &rows, &json, &self.asked),
            None => {
                let keys = self.keys.get_or_insert_with(|| {
                    let order: Vec<&str> = <R::Out as Serializer>::FIELDS
                        .iter()
                        .map(|f| f.name)
                        .collect();
                    field_keys(&json, &order)
                });
                every_field_of(R::PATH, keys, &json)
            }
        })
    }
}

/// The rows as JSON, the files' URLs asked for first when the store has
/// not given them yet; the rows given back (held across the wait, not
/// borrowed: an output need not be `Sync`).
pub(crate) async fn json_of<O: serde::Serialize>(
    ctx: &Ctx,
    rows: Vec<O>,
) -> Result<(Vec<O>, Vec<Value>), ApiError> {
    let (mut json, missing) = crate::files::to_json(ctx, &rows);
    if !missing.is_empty() {
        crate::files::ask(ctx, missing).await;
        json = crate::files::to_json(ctx, &rows).0;
    }
    let json = match json? {
        Value::Array(rows) => rows,
        _ => Vec::new(),
    };
    Ok((rows, json))
}
