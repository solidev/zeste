//! A JSON column's binary form: a `jsonb` is a version byte (1) and the
//! JSON's text, a `json` the text alone. Read straight into `T` by serde
//! (no `serde_json::Value` in between); a value that is not a `T` is an
//! error that says where serde stopped (`storages_6m[2]: invalid type…`).

use std::error::Error;

use bytes::{BufMut, BytesMut};
use postgres_types::{FromSql, IsNull, ToSql, Type, to_sql_checked};

use super::Json;

type Boxed = Box<dyn Error + Sync + Send>;

/// The version of `jsonb`'s binary form.
const JSONB_VERSION: u8 = 1;

impl<'a, T: serde::de::DeserializeOwned> FromSql<'a> for Json<T> {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        let text = match *ty {
            Type::JSONB => match raw.split_first() {
                Some((&JSONB_VERSION, text)) => text,
                _ => return Err("a jsonb value of an unknown version".into()),
            },
            _ => raw,
        };
        read(text).map(Json)
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::JSONB || *ty == Type::JSON
    }
}

/// `text` read as a `T`, the error naming the place of the mistake.
fn read<T: serde::de::DeserializeOwned>(text: &[u8]) -> Result<T, Boxed> {
    let mut reader = serde_json::Deserializer::from_slice(text);
    serde_path_to_error::deserialize(&mut reader).map_err(|error| {
        let path = error.path().to_string();
        let name = std::any::type_name::<T>();
        format!("the JSON is not a `{name}`: at `{path}`: {}", error.inner()).into()
    })
}

impl<T: serde::Serialize + std::fmt::Debug> ToSql for Json<T> {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        if *ty == Type::JSONB {
            out.put_u8(JSONB_VERSION);
        }
        serde_json::to_writer(out.writer(), &self.0)?;
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::JSONB || *ty == Type::JSON
    }

    to_sql_checked!();
}
