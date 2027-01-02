//! Exports: a list (or one object) answered as a spreadsheet.
//!
//! `GET /stations?fields=name,platforms&format=xlsx`, or the same with
//! `Accept: application/xlsx`. The rows are the list's, with its filters,
//! search, ordering and field selection. They are written as a [`Sheet`]
//! by an export serializer (`#[derive(Export)]`, given to the resource
//! with `exports(..)`), or, without one, a column per field. A [`Format`]
//! writes the sheet: xlsx and CSV are plugins of `zeste`.
//!
//! An export serializer is written from the output it exports:
//!
//! ```ignore
//! # // from: examples/api/src/stations/exports.rs#export
//! #[derive(Export)]
//! #[export(of = StationOut, sheet = "Stations", name = "default")]
//! pub struct StationXlsx {
//!     #[column(label = "Name", width = 24.0)]
//!     pub name: Column,
//!     #[column(label = "Region", from = region_details.name)]
//!     pub region: Column,
//!     #[column(label = "Platforms", style = "count")]
//!     pub platforms: Column,
//!     #[column(label = "Position", with = position, needs(position))]
//!     pub position: Column,
//!     #[columns(with = flags, needs(flags))]
//!     pub flags: Columns,
//! }
//!
//! fn position(station: &StationOut) -> Option<String> {
//!     let point = station.position.flatten()?;
//!     Some(format!("{:.4}, {:.4}", point.lat, point.lng))
//! }
//!
//! /// A column per flag the exported stations have.
//! fn flags(station: &StationOut) -> Vec<(String, String, Cell)> {
//!     let flags = station.flags.iter().flatten();
//!     flags
//!         .map(|flag| (format!("flag_{flag}"), flag.clone(), Cell::from("x")))
//!         .collect()
//! }
//! ```
//!
//! A `from` column reads the answer's JSON (a nested output's field by
//! its path); a `with` column calls a function of the typed output. A
//! column whose field the request did not select is left out.

mod csv;
mod stream;
#[cfg(test)]
mod tests;

pub use csv::Csv;
pub(crate) use stream::{json_of, streamable, streamed};

use std::collections::HashMap;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use serde_json::Value;
use zeste_query::Interval;

use crate::fields::FieldSet;

/// A cell's value.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// No value: an empty cell (a JSON `null`).
    Empty,
    /// Text.
    Text(String),
    /// An integer.
    Int(i64),
    /// A number that is not an integer.
    Number(f64),
    /// A boolean.
    Bool(bool),
    /// A date, written as a date by a format that has them.
    Date(Date),
    /// A date and time, of no time zone (UTC, for a timestamp).
    DateTime(DateTime),
    /// A time of day: a time cell, `HH:MM:SS` in a text.
    Time(Time),
    /// A length of time: a duration cell (`[h]:mm:ss`), its ISO 8601
    /// text (`PT2H30M`) in a format without types.
    Duration(Interval),
    /// A link: its address, the text shown.
    Link {
        /// The address it opens.
        url: String,
        /// The text shown.
        text: String,
    },
    /// A formula, without its `=`.
    Formula(String),
}

impl Cell {
    /// A link to `url`, showing `text`.
    pub fn link(url: &str, text: &str) -> Cell {
        Cell::Link {
            url: url.to_owned(),
            text: text.to_owned(),
        }
    }

    /// The cell a JSON value of an answer is: a date or a time for the
    /// texts that are one, a link for a file (`{url, name}`), the items of
    /// a list of scalars joined with `, `.
    pub fn from_json(value: &Value) -> Cell {
        match value {
            Value::Null => Cell::Empty,
            Value::Bool(b) => Cell::Bool(*b),
            Value::Number(n) => match n.as_i64() {
                Some(i) => Cell::Int(i),
                None => Cell::Number(n.as_f64().unwrap_or(0.0)),
            },
            Value::String(text) => {
                if text.len() == 10
                    && let Ok(date) = Date::strptime("%Y-%m-%d", text)
                {
                    return Cell::Date(date);
                }
                if text.len() >= 19 && text.as_bytes().get(10) == Some(&b'T') {
                    if let Some(at) = crate::dates::rfc3339(text) {
                        return at.into();
                    }
                    if let Ok(at) = DateTime::strptime("%Y-%m-%dT%H:%M:%S%.f", text) {
                        return Cell::DateTime(at);
                    }
                }
                if let Some(cell) = Cell::time_or_duration(text) {
                    return cell;
                }
                Cell::Text(text.clone())
            }
            Value::Array(items) if items.iter().all(|i| !i.is_object() && !i.is_array()) => {
                Cell::Text(
                    items
                        .iter()
                        .map(|i| match i {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                )
            }
            Value::Object(object) if object.get("url").is_some_and(Value::is_string) => {
                let url = object["url"].as_str().unwrap_or_default();
                let text = object.get("name").and_then(Value::as_str).unwrap_or(url);
                Cell::link(url, text)
            }
            other => Cell::Text(other.to_string()),
        }
    }

    /// A time of day (`14:30:00`, `14:30:00.250`) or an interval as an
    /// answer writes it (ISO 8601, `PT2H30M`).
    fn time_or_duration(text: &str) -> Option<Cell> {
        let bytes = text.as_bytes();
        if text.len() >= 8 && bytes.get(2) == Some(&b':') && bytes.get(5) == Some(&b':') {
            return Time::strptime("%H:%M:%S%.f", text).ok().map(Cell::Time);
        }
        if text.starts_with('P') || text.starts_with("-P") {
            return text.parse::<Interval>().ok().map(Cell::Duration);
        }
        None
    }

    /// As text, for a format without types (CSV).
    pub fn text(&self) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Text(t) => t.clone(),
            Cell::Int(i) => i.to_string(),
            Cell::Number(n) => n.to_string(),
            Cell::Bool(b) => b.to_string(),
            Cell::Date(d) => d.strftime("%Y-%m-%d").to_string(),
            Cell::DateTime(t) => t.strftime("%Y-%m-%d %H:%M:%S").to_string(),
            Cell::Time(t) => t.strftime("%H:%M:%S").to_string(),
            Cell::Duration(d) => d.to_string(),
            Cell::Link { url, .. } => url.clone(),
            Cell::Formula(f) => format!("={f}"),
        }
    }
}

macro_rules! cells {
    ($($t:ty => $v:ident $(as $as:ty)?),* $(,)?) => {$(
        impl From<$t> for Cell {
            fn from(value: $t) -> Cell {
                Cell::$v(value $(as $as)?)
            }
        }
    )*};
}
cells!(i64 => Int, i32 => Int as i64, i16 => Int as i64, u32 => Int as i64, f64 => Number, f32 => Number as f64, bool => Bool, Date => Date, DateTime => DateTime, Time => Time, Interval => Duration, String => Text);

impl From<&str> for Cell {
    fn from(value: &str) -> Cell {
        Cell::Text(value.to_owned())
    }
}

impl From<Timestamp> for Cell {
    fn from(value: Timestamp) -> Cell {
        Cell::DateTime(TimeZone::UTC.to_datetime(value))
    }
}

impl<T: Into<Cell>> From<Option<T>> for Cell {
    fn from(value: Option<T>) -> Cell {
        value.map_or(Cell::Empty, Into::into)
    }
}

impl From<Vec<String>> for Cell {
    fn from(value: Vec<String>) -> Cell {
        Cell::Text(value.join(", "))
    }
}

/// Where a column's values come from.
pub enum Read<O> {
    /// The answer's JSON, by a path of field names (`location_details`,
    /// `city`).
    Json(&'static [&'static str]),
    /// A function of the typed output.
    Typed(fn(&O) -> Cell),
}

/// A column of an export serializer.
pub struct ColumnDef<O> {
    /// Its key: the field of the export serializer.
    pub key: &'static str,
    /// Its header, as the sheet shows it.
    pub label: &'static str,
    /// In characters (Excel's unit); the format's default when none.
    pub width: Option<f64>,
    /// The name of the style of its cells, as the format knows it.
    pub style: Option<&'static str>,
    /// The name of the style of its header.
    pub header_style: Option<&'static str>,
    /// The output's fields it needs: it is left out when one is not
    /// selected. A `from` column needs the first field of its path.
    pub needs: &'static [&'static str],
    /// Where its values come from.
    pub read: Read<O>,
}

/// Columns made from the rows: one per key a function gives, in the order
/// keys first appear. `(key, label, value)`.
pub struct ColumnsDef<O> {
    /// The output's fields it needs: the columns are left out when one is not
    /// selected.
    pub needs: &'static [&'static str],
    /// The name of the style of their cells.
    pub style: Option<&'static str>,
    /// The name of the style of their headers.
    pub header_style: Option<&'static str>,
    /// Their width, in characters; the format's default when none.
    pub width: Option<f64>,
    /// The columns of one row: `(key, label, value)` each.
    pub read: fn(&O) -> Vec<(String, String, Cell)>,
}

/// One part of an export serializer, in its order.
pub enum Part<O> {
    /// One column (a field of type [`Column`]).
    Column(ColumnDef<O>),
    /// Columns made from the rows (a field of type [`Columns`]).
    Columns(ColumnsDef<O>),
}

/// An export serializer: its name (`?export=`), its sheet's name, its
/// columns.
pub struct ExportDef<O> {
    /// Its name, what `?export=` gives: the first is the default.
    pub name: &'static str,
    /// The name of its sheet.
    pub sheet: &'static str,
    /// Its columns, in their order.
    pub parts: Vec<Part<O>>,
}

/// What `#[derive(Export)]` implements.
pub trait Export: 'static {
    /// The output it exports (`#[export(of = …)]`).
    type Of;
    /// Its definition: its name, its sheet, its columns.
    fn def() -> ExportDef<Self::Of>;
}

/// Does `fields` hold one named `name`? For the derive's checks.
pub const fn has_field(fields: &[crate::fields::FieldDef], name: &str) -> bool {
    let mut i = 0;
    while i < fields.len() {
        if crate::behaviour::has_columns(&[fields[i].name], &[name]) {
            return true;
        }
        i += 1;
    }
    false
}

/// A field of an export serializer that is one column.
#[derive(Debug, Clone, Copy, Default)]
pub struct Column;

/// A field of an export serializer that is columns made from the rows.
#[derive(Debug, Clone, Copy, Default)]
pub struct Columns;

/// A column of a sheet.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SheetColumn {
    /// Its key, unique in the sheet.
    pub key: String,
    /// Its header.
    pub label: String,
    /// Its width in characters; the format's default when none.
    pub width: Option<f64>,
    /// The name of the style of its cells.
    pub style: Option<String>,
    /// The name of the style of its header.
    pub header_style: Option<String>,
}

/// What a format writes: columns, and rows of cells.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sheet {
    /// Its name (a spreadsheet's tab).
    pub name: String,
    /// Its columns, in their order.
    pub columns: Vec<SheetColumn>,
    /// Its rows, a cell per column.
    pub rows: Vec<Vec<Cell>>,
    /// A last row apart from the others (totals), a cell per column; none
    /// when empty. A format of rows alone (CSV) leaves it out.
    pub footer: Vec<Cell>,
}

fn at<'v>(json: &'v Value, path: &[&str]) -> &'v Value {
    path.iter()
        .fold(json, |v, k| v.get(k).unwrap_or(&Value::Null))
}

/// The sheet of `rows` (with their JSON, `json`) by `def`.
pub fn build<O>(def: &ExportDef<O>, rows: &[O], json: &[Value], fields: &FieldSet) -> Sheet {
    let selected = |needs: &[&str]| needs.iter().all(|n| fields.has(n));
    let mut columns = Vec::new();
    // Each sheet column: how to read a row's cell.
    let mut readers: Vec<Box<dyn Fn(usize) -> Cell + '_>> = Vec::new();
    for part in &def.parts {
        match part {
            Part::Column(c) => {
                if !selected(c.needs) {
                    continue;
                }
                columns.push(SheetColumn {
                    key: c.key.to_owned(),
                    label: c.label.to_owned(),
                    width: c.width,
                    style: c.style.map(str::to_owned),
                    header_style: c.header_style.map(str::to_owned),
                });
                match &c.read {
                    Read::Json(path) => {
                        let path = *path;
                        readers.push(Box::new(move |i| Cell::from_json(at(&json[i], path))));
                    }
                    Read::Typed(f) => {
                        let f = *f;
                        readers.push(Box::new(move |i| f(&rows[i])));
                    }
                }
            }
            Part::Columns(c) => {
                if !selected(c.needs) {
                    continue;
                }
                let made: Vec<Vec<(String, String, Cell)>> = rows.iter().map(c.read).collect();
                let mut keys: Vec<(String, String)> = Vec::new();
                for row in &made {
                    for (key, label, _) in row {
                        if !keys.iter().any(|(k, _)| k == key) {
                            keys.push((key.clone(), label.clone()));
                        }
                    }
                }
                let made = Arc::new(made);
                for (key, label) in keys {
                    columns.push(SheetColumn {
                        key: key.clone(),
                        label,
                        width: c.width,
                        style: c.style.map(str::to_owned),
                        header_style: c.header_style.map(str::to_owned),
                    });
                    let made = made.clone();
                    readers.push(Box::new(move |i| {
                        made[i]
                            .iter()
                            .find(|(k, _, _)| *k == key)
                            .map_or(Cell::Empty, |(_, _, v)| v.clone())
                    }));
                }
            }
        }
    }
    let rows = (0..rows.len())
        .map(|i| readers.iter().map(|read| read(i)).collect())
        .collect();
    Sheet {
        name: def.sheet.to_owned(),
        columns,
        rows,
        footer: Vec::new(),
    }
}

/// Without an export serializer: a column per field the answer has, in
/// the output's order, labelled by its name.
pub fn every_field(name: &str, json: &[Value], order: &[&str]) -> Sheet {
    let keys = field_keys(json, order);
    every_field_of(name, &keys, json)
}

/// The keys the rows of `json` have, in the output's `order`.
pub(crate) fn field_keys(json: &[Value], order: &[&str]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for row in json {
        if let Value::Object(object) = row {
            for key in object.keys() {
                if !keys.contains(key) {
                    keys.push(key.clone());
                }
            }
        }
    }
    let rank: HashMap<&str, usize> = order.iter().enumerate().map(|(i, k)| (*k, i)).collect();
    keys.sort_by_key(|k| rank.get(k.as_str()).copied().unwrap_or(usize::MAX));
    keys
}

/// The sheet of `json`, a column per key of `keys`.
pub(crate) fn every_field_of(name: &str, keys: &[String], json: &[Value]) -> Sheet {
    Sheet {
        name: name.to_owned(),
        columns: keys
            .iter()
            .map(|k| SheetColumn {
                key: k.clone(),
                label: k.clone(),
                width: None,
                style: None,
                header_style: None,
            })
            .collect(),
        rows: json
            .iter()
            .map(|row| keys.iter().map(|k| Cell::from_json(&row[k])).collect())
            .collect(),
        footer: Vec::new(),
    }
}

/// What writes a sheet: xlsx, CSV.
pub trait Format: Send + Sync + 'static {
    /// The value of `?format=`.
    fn name(&self) -> &'static str;
    /// What `Accept` may ask for it with.
    fn media_types(&self) -> &[&'static str];
    /// The answer's `Content-Type`.
    fn content_type(&self) -> &'static str;
    /// The extension of its file's name (`xlsx`, `csv`).
    fn extension(&self) -> &'static str;
    /// The sheet as the file's bytes, or why it cannot be written.
    fn write(&self, sheet: &Sheet) -> Result<Vec<u8>, String>;
    /// A writer of the file as its rows come, for a format that can be
    /// sent before its end (CSV); `None` (the default) for one written
    /// whole (xlsx, a zip whose index comes last): its export is then
    /// held, and capped as a list is.
    fn stream(&self) -> Option<Box<dyn StreamWriter>> {
        None
    }
}

/// Writes a file as its rows come ([`Format::stream`]): the header, then
/// each batch of rows, then the end; each call gives the bytes to send.
pub trait StreamWriter: Send {
    /// The file's start: its header line.
    fn header(&mut self, columns: &[SheetColumn]) -> Vec<u8>;
    /// A batch of rows, a cell per column.
    fn rows(&mut self, rows: &[Vec<Cell>]) -> Vec<u8>;
    /// The file's end, after the last row.
    fn end(&mut self) -> Vec<u8> {
        Vec::new()
    }
}

/// The formats the application has: a service its plugins fill.
#[derive(Clone, Default)]
pub struct Formats(pub Arc<[Arc<dyn Format>]>);

/// The query parameters an export reads, not filters.
pub const PARAMS: [&str; 2] = ["format", "export"];

impl Formats {
    /// The format a request asks for: `?format=`, or a media type of its
    /// `Accept`, the first it names; none when JSON comes before (an
    /// `Accept` that lists every type an operation answers, as a
    /// documentation page's "try it" sends, JSON first).
    pub fn chosen(&self, format: Option<&str>, accept: Option<&str>) -> Option<Arc<dyn Format>> {
        if let Some(name) = format {
            return self.0.iter().find(|f| f.name() == name).cloned();
        }
        let accept = accept?;
        for asked in accept
            .split(',')
            .map(|part| part.split(';').next().unwrap_or("").trim())
        {
            if asked == "application/json" {
                return None;
            }
            if let Some(format) = self.0.iter().find(|f| f.media_types().contains(&asked)) {
                return Some(format.clone());
            }
        }
        None
    }
}
