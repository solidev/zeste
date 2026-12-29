//! serde's side of the strict reading: a deserializer around another, so
//! that every date of a body is read in its one format, however deep it is
//! in the type read, one of the application's included.
//!
//! jiff's types ask their deserializer for a text (`deserialize_str`) with
//! a visitor of jiff's: that is where the text is checked, before jiff
//! sees it. Everything else goes through unchanged. A type that reads its
//! text itself (zeste-django's formats, an application's `with = …`) is not
//! jiff's visitor, and keeps its format.
//!
//! serde itself reads some values into a buffer first, which hides them
//! from here: what is inside `#[serde(flatten)]`, `#[serde(untagged)]` or
//! `#[serde(tag = "…")]`. A date there is read strictly when its field
//! says so, as any date zeste does not read:
//!
//! ```
//! # use zeste_api::serde;
//! #[derive(serde::Deserialize)]
//! #[serde(tag = "kind")]
//! enum Change {
//!     Moved {
//!         #[serde(with = "zeste_api::dates::strict")] // `zeste::api::dates::strict`
//!         day: jiff::civil::Date,
//!     },
//! }
//! # let read = |text| zeste_api::serde_json::from_str::<Change>(text);
//! # assert!(read(r#"{"kind": "Moved", "day": "2026-01-02"}"#).is_ok());
//! let refused = read(r#"{"kind": "Moved", "day": "20260102"}"#);
//! assert!(refused.is_err());
//! ```

mod access;
mod deserializer;

use std::any::type_name;
use std::fmt;

use serde::de::{DeserializeOwned, Error, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use serde_json::Value;

use super::format::Format;

/// A deserializer whose dates are read strictly.
struct Strict<D>(D);

/// `#[serde(with = "zeste::api::dates::strict")]`: the field's dates read
/// strictly. For any type: a `Date`, an `Option<Timestamp>` (add
/// `#[serde(default)]` for a key that may be missing), a struct of them.
pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    T::deserialize(Strict(deserializer))
}

/// The other half of `#[serde(with = …)]`: the value as it writes itself.
pub fn serialize<T: Serialize, S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
    value.serialize(serializer)
}

/// A client's JSON read as a `T`, its dates strictly.
pub(crate) fn from_value<T: DeserializeOwned>(value: &Value) -> serde_json::Result<T> {
    deserialize(value)
}

/// A client's JSON text read as a `T`, its dates strictly.
pub(crate) fn from_str<T: DeserializeOwned>(text: &str) -> serde_json::Result<T> {
    let mut reader = serde_json::Deserializer::from_str(text);
    let value = deserialize(&mut reader)?;
    reader.end()?;
    Ok(value)
}

/// [`from_value`], its error with the path to the value refused.
pub(crate) fn located<T: DeserializeOwned>(
    value: &Value,
) -> Result<T, serde_path_to_error::Error<serde_json::Error>> {
    let mut track = serde_path_to_error::Track::new();
    let reader = serde_path_to_error::Deserializer::new(value, &mut track);
    deserialize(reader).map_err(|error| serde_path_to_error::Error::new(track.path(), error))
}

/// The format of the text that the visitor `V` reads, when it is jiff's
/// own of a date type.
fn format_of<'de, V: Visitor<'de>>() -> Option<Format> {
    let jiffs = type_name::<V>()
        .trim_start_matches('<')
        .starts_with("jiff::");
    Format::of::<V::Value>().filter(|_| jiffs)
}

/// jiff's visitor of a date, given only a text of its format.
struct Text<V> {
    visitor: V,
    format: Format,
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Text<V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.format.expected())
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<V::Value, E> {
        // jiff's own sentence (a 30th of February) is in its words.
        let refused = |_: E| E::custom(self.format.message().english());
        match self.format.fits(text) {
            true => self.visitor.visit_str(text).map_err(refused),
            false => Err(E::custom(self.format.message().english())),
        }
    }
}
