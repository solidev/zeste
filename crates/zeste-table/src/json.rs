//! A table read from JSON, checked, and written to it: what is left out
//! (no header, no columns, no merge) is not written.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, Serializer};
use zeste_query::i18n::Language;

use crate::cell::{Cell, Texts, is_one};
use crate::table::{Column, Merge, Table};

/// A mistake, its sentence kept for who sent the table.
fn said<E: de::Error>(sentence: impl fmt::Display) -> E {
    E::custom(format!("{}{sentence}", zeste_query::FOR_THE_CLIENT))
}

/// The JSON as it comes: not checked yet.
#[derive(serde::Deserialize)]
#[serde(
    deny_unknown_fields,
    rename = "Table",
    bound(deserialize = "L: Language")
)]
struct Read<L> {
    #[serde(default)]
    head: usize,
    #[serde(default)]
    columns: Vec<Column>,
    rows: Vec<Vec<Cell<L>>>,
    #[serde(default)]
    merges: Vec<Merge>,
}

/// The JSON as it is written.
#[derive(serde::Serialize)]
#[serde(rename = "Table", bound(serialize = "L: Language"))]
struct Written<'a, L> {
    #[serde(skip_serializing_if = "is_zero")]
    head: usize,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    columns: &'a [Column],
    rows: &'a [Vec<Cell<L>>],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    merges: &'a [Merge],
}

fn is_zero(head: &usize) -> bool {
    *head == 0
}

impl<'de, L: Language> Deserialize<'de> for Table<L> {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Table<L>, D::Error> {
        let read = Read::<L>::deserialize(reader)?;
        let table = Table {
            head: read.head,
            columns: read.columns,
            rows: read.rows,
            merges: read.merges,
        };
        table.checked().map_err(said)
    }
}

impl<L: Language> Serialize for Table<L> {
    fn serialize<S: Serializer>(&self, writer: S) -> Result<S::Ok, S::Error> {
        let written = Written {
            head: self.head,
            columns: &self.columns,
            rows: &self.rows,
            merges: &self.merges,
        };
        written.serialize(writer)
    }
}

impl<L: Language> Serialize for Cell<L> {
    fn serialize<S: Serializer>(&self, writer: S) -> Result<S::Ok, S::Error> {
        match self {
            Cell::Common(text) => writer.serialize_str(text),
            Cell::By(texts) => {
                let mut map = writer.serialize_map(None)?;
                for (lang, text) in texts.iter() {
                    map.serialize_entry(lang.code(), text)?;
                }
                map.end()
            }
        }
    }
}

impl<'de, L: Language> Deserialize<'de> for Cell<L> {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Cell<L>, D::Error> {
        // With one language, a text and nothing else.
        match is_one::<L>() {
            true => reader.deserialize_str(CellReader(PhantomData)),
            false => reader.deserialize_any(CellReader(PhantomData)),
        }
    }
}

struct CellReader<L>(PhantomData<L>);

impl<'de, L: Language> Visitor<'de> for CellReader<L> {
    type Value = Cell<L>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match is_one::<L>() {
            true => f.write_str("a string"),
            false => write!(
                f,
                "a text, or a text per language ({})",
                L::CODES.join(", ")
            ),
        }
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Cell<L>, E> {
        Ok(Cell::Common(text.to_owned()))
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<Cell<L>, E> {
        Ok(Cell::Common(text))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Cell<L>, A::Error> {
        if is_one::<L>() {
            return Err(de::Error::invalid_type(de::Unexpected::Map, &self));
        }
        let mut texts = Texts::new();
        while let Some(code) = map.next_key::<String>()? {
            let lang = L::parse(&code).ok_or_else(|| {
                let codes = L::CODES.join(", ");
                said(format!("\"{code}\" is not one of {codes}."))
            })?;
            texts.set(lang, map.next_value::<String>()?);
        }
        Ok(Cell::By(texts))
    }
}
