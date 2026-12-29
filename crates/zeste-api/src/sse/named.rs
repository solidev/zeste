//! An event that names itself: the value of an enum of events
//! (`#[derive(SseEvents)]`), told from any other value by how it
//! serializes.
//!
//! The derive writes `Serialize` as serde writes a variant of an enum
//! named [`EVENTS`] (`{"progress": <data>}` in JSON), the variant's name
//! the event's. [`split`] serializes an event once with [`Probe`], which
//! only accepts such a variant and gives back its name and its data
//! alone; anything else is refused at its first call, and the event is
//! then sent whole, unnamed. So `Sse<T>` needs no other bound than
//! `Serialize`.

use serde::Serialize;
use serde::ser::{Error as _, Impossible, Serializer};
use serde_json::{Map, Value, json};

/// The key of the mark an enum of events' schema carries: its events by
/// name, which the document writes in `x-sse-events` (and takes out).
pub(crate) const NAMES: &str = "x-zeste-sse-events";

/// The name the derive gives the enum when it serializes a variant: what
/// tells an enum of events.
#[doc(hidden)]
pub const EVENTS: &str = "$zeste::sse::Events";

/// An event's name and data (JSON, one line), when it is a variant of an
/// enum of events; `None` for any other value.
pub(super) fn split<T: Serialize + ?Sized>(event: &T) -> Option<(&'static str, String)> {
    event.serialize(Probe).ok()
}

/// The schema of an enum of events, from each event's name and schema:
/// what the derive's `JsonSchema` answers, a `oneOf` marked with the names.
#[doc(hidden)]
pub fn events_schema(events: Vec<(&'static str, Value)>) -> Value {
    let mut one_of: Vec<Value> = Vec::new();
    for (_, schema) in &events {
        if !one_of.contains(schema) {
            one_of.push(schema.clone());
        }
    }
    let names: Map<String, Value> = events
        .into_iter()
        .map(|(name, schema)| (name.to_owned(), schema))
        .collect();
    json!({ "oneOf": one_of, NAMES: names })
}

/// A serializer that accepts an enum of events' variant only.
struct Probe;

/// Why the probe refused: not a variant of an enum of events (or its data
/// would not serialize, which the whole event's serialization then says).
fn refused() -> serde_json::Error {
    serde_json::Error::custom("not an event that names itself")
}

/// The methods the probe refuses, every one but the variants'.
macro_rules! refuse {
    ($($method:ident($($arg:ty),*)),* $(,)?) => {
        $(fn $method(self, $(_: $arg),*) -> Result<Self::Ok, Self::Error> {
            Err(refused())
        })*
    };
}

impl Serializer for Probe {
    type Ok = (&'static str, String);
    type Error = serde_json::Error;
    type SerializeSeq = Impossible<Self::Ok, Self::Error>;
    type SerializeTuple = Impossible<Self::Ok, Self::Error>;
    type SerializeTupleStruct = Impossible<Self::Ok, Self::Error>;
    type SerializeTupleVariant = Impossible<Self::Ok, Self::Error>;
    type SerializeMap = Impossible<Self::Ok, Self::Error>;
    type SerializeStruct = Impossible<Self::Ok, Self::Error>;
    type SerializeStructVariant = Impossible<Self::Ok, Self::Error>;

    refuse!(
        serialize_bool(bool),
        serialize_i8(i8),
        serialize_i16(i16),
        serialize_i32(i32),
        serialize_i64(i64),
        serialize_u8(u8),
        serialize_u16(u16),
        serialize_u32(u32),
        serialize_u64(u64),
        serialize_f32(f32),
        serialize_f64(f64),
        serialize_char(char),
        serialize_str(&str),
        serialize_bytes(&[u8]),
        serialize_none(),
        serialize_unit(),
        serialize_unit_struct(&'static str),
    );

    /// A variant without a value: its data is `null` (an event with no
    /// data line is not dispatched by the browser).
    fn serialize_unit_variant(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        match name == EVENTS {
            true => Ok((variant, "null".to_owned())),
            false => Err(refused()),
        }
    }

    /// A variant with its value: the value alone is the data.
    fn serialize_newtype_variant<V: Serialize + ?Sized>(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
        value: &V,
    ) -> Result<Self::Ok, Self::Error> {
        match name == EVENTS {
            true => Ok((variant, serde_json::to_string(value)?)),
            false => Err(refused()),
        }
    }

    fn serialize_some<V: Serialize + ?Sized>(self, _: &V) -> Result<Self::Ok, Self::Error> {
        Err(refused())
    }

    fn serialize_newtype_struct<V: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: &V,
    ) -> Result<Self::Ok, Self::Error> {
        Err(refused())
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(refused())
    }

    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(refused())
    }

    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(refused())
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(refused())
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Err(refused())
    }

    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Err(refused())
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(refused())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the derive writes for `enum E { Progress(u32), Done }`.
    enum E {
        Progress(u32),
        Done,
    }

    impl Serialize for E {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            match self {
                E::Progress(v) => s.serialize_newtype_variant(EVENTS, 0, "progress", v),
                E::Done => s.serialize_unit_variant(EVENTS, 1, "done"),
            }
        }
    }

    /// An ordinary enum, as serde derives it.
    #[derive(Serialize)]
    enum Plain {
        Progress(u32),
    }

    #[test]
    fn an_event_of_an_enum_of_events_is_split() {
        assert_eq!(split(&E::Progress(3)), Some(("progress", "3".to_owned())));
        assert_eq!(split(&E::Done), Some(("done", "null".to_owned())));
        assert_eq!(
            serde_json::to_string(&E::Progress(3)).unwrap(),
            r#"{"progress":3}"#
        );
    }

    #[test]
    fn any_other_value_is_not() {
        assert_eq!(split(&3), None);
        assert_eq!(split(&Plain::Progress(3)), None);
        assert_eq!(split(&Some(E::Done)), None);
        assert_eq!(split(&vec![1]), None);
    }
}
