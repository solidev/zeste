//! What `zeste dbcheck` reads a typed JSON column's rows with
//! ([`ColumnDef::json`](crate::ColumnDef::json)): [`JsonCheck`], made for
//! a `Json<T>` column by the `Model` derive ([`JsonCheckOf`]), none for
//! any JSON.

use std::marker::PhantomData;

use serde_path_to_error::Segment;

use super::{Json, JsonPaths};

/// How a typed JSON column's value is read: its type's name, and a
/// function that reads a value's text as it, telling where and why it
/// is not one.
#[derive(Debug, Clone, Copy)]
pub struct JsonCheck {
    /// The type's name (`std::any::type_name`).
    pub type_name: fn() -> &'static str,
    /// The text read as the type: the place of the mistake
    /// (`storages_6m[]`, indexes left out so that rows group) and its
    /// reason (the value left out).
    pub read: fn(&str) -> Result<(), (String, String)>,
}

/// A JSON column's [`JsonCheck`], when it is typed: `JsonCheckOf::<Json<T>>::CHECK`
/// (with [`NotJsonChecked`] in scope, for every other column type).
pub struct JsonCheckOf<T>(PhantomData<fn() -> T>);

impl<T: JsonPaths + serde::de::DeserializeOwned> JsonCheckOf<Json<T>> {
    /// `T`'s check, none for any JSON.
    pub const CHECK: Option<JsonCheck> = match T::TYPED {
        true => Some(JsonCheck {
            type_name: std::any::type_name::<T>,
            read: read::<T>,
        }),
        false => None,
    };
}

/// What [`JsonCheckOf`] gives a type that is not a JSON column's: none.
pub trait NotJsonChecked {
    /// No check.
    const CHECK: Option<JsonCheck> = None;
}

impl<T> NotJsonChecked for JsonCheckOf<T> {}

/// `text` read as a `T`.
fn read<T: serde::de::DeserializeOwned>(text: &str) -> Result<(), (String, String)> {
    let mut reader = serde_json::Deserializer::from_str(text);
    match serde_path_to_error::deserialize::<_, T>(&mut reader) {
        Ok(_) => Ok(()),
        Err(error) => Err((place(error.path()), reason(&error.inner().to_string()))),
    }
}

/// The place, its indexes left out: `storages_6m[]`, `params.bonuses`.
fn place(path: &serde_path_to_error::Path) -> String {
    let mut out = String::new();
    for segment in path.iter() {
        match segment {
            Segment::Seq { .. } => out.push_str("[]"),
            Segment::Map { key } => push_key(&mut out, key),
            Segment::Enum { variant } => push_key(&mut out, variant),
            Segment::Unknown => push_key(&mut out, "?"),
        }
    }
    out
}

fn push_key(out: &mut String, key: &str) {
    if !out.is_empty() {
        out.push('.');
    }
    out.push_str(key);
}

/// serde's reason, the value and the place in the text left out:
/// `invalid type: string, expected i64`.
pub(crate) fn reason(message: &str) -> String {
    let message = message.split(" at line ").next().unwrap_or_default();
    let message = message
        .strip_prefix(crate::FOR_THE_CLIENT)
        .unwrap_or(message);
    match message.strip_prefix("invalid type: ") {
        Some(rest) => match rest.split_once(", expected ") {
            Some((got, expected)) => {
                let kind = got.split_whitespace().next().unwrap_or(got);
                format!("invalid type: {kind}, expected {expected}")
            }
            None => message.to_owned(),
        },
        None => message.to_owned(),
    }
}
