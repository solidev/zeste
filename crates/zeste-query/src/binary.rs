//! [`Bytes`]: a binary column (`bytea`), Django's `BinaryField`. Its own
//! type, not `Vec<u8>` (which a model reads as an array of numbers):
//! `bytea` without `sql = …`, base64 in JSON as DRF sends it, and its
//! path's `length()` (`octet_length`).

use std::ops::Deref;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::expr::Expr;
use crate::path::{Path, Typed};
use crate::sql_type::SqlType;
use crate::value::{ToValue, Value};

/// The bytes of a `bytea` column: `pub hash: Bytes`. Read as a slice
/// (`&hash[..4]`), made from a `Vec<u8>` or a `&[u8]` (`.into()`); in
/// JSON, a text in base64.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Bytes(pub Vec<u8>);

impl Bytes {
    /// The bytes, owned.
    pub fn into_inner(self) -> Vec<u8> {
        self.0
    }
}

impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl From<Vec<u8>> for Bytes {
    fn from(bytes: Vec<u8>) -> Self {
        Bytes(bytes)
    }
}

impl From<&[u8]> for Bytes {
    fn from(bytes: &[u8]) -> Self {
        Bytes(bytes.to_vec())
    }
}

/// In base64 (with its padding), as DRF sends a `BinaryField`.
impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(&self.0))
    }
}

/// From base64; a text that is not is refused with a sentence.
impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD
            .decode(text.as_bytes())
            .map(Bytes)
            .map_err(|_| serde::de::Error::custom("not bytes in base64"))
    }
}

/// Sent as the bytes themselves, `bytea`'s binary form.
impl ToValue for Bytes {
    fn to_value(self) -> Value {
        Value::Binary(self.0)
    }
}

impl SqlType for Bytes {
    const SQL: &'static str = "bytea";
}

/// What a binary column measures, on its path and on an expression.
macro_rules! bytes_ops {
    ($ty:ident) => {
        impl<N> $ty<Bytes, N> {
            /// How many bytes (`octet_length`), Django's `Length` on a
            /// `BinaryField`.
            pub fn length(self) -> Typed<i32, N> {
                Typed::new(Expr::Func("octet_length", vec![self.into_expr()]))
            }
        }
    };
}

bytes_ops!(Path);

bytes_ops!(Typed);

#[cfg(feature = "postgres")]
mod postgres {
    use std::error::Error;

    use bytes::BytesMut;
    use postgres_types::{FromSql, IsNull, ToSql, Type, to_sql_checked};

    use super::Bytes;

    type Boxed = Box<dyn Error + Sync + Send>;

    impl<'a> FromSql<'a> for Bytes {
        fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
            Vec::<u8>::from_sql(ty, raw).map(Bytes)
        }

        fn accepts(ty: &Type) -> bool {
            <Vec<u8> as FromSql>::accepts(ty)
        }
    }

    impl ToSql for Bytes {
        fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
            self.0.to_sql(ty, out)
        }

        fn accepts(ty: &Type) -> bool {
            <Vec<u8> as ToSql>::accepts(ty)
        }

        to_sql_checked!();
    }
}

#[cfg(test)]
mod tests {
    use super::Bytes;

    #[test]
    fn base64_both_ways() {
        let bytes = Bytes(vec![0, 1, 254, 255]);
        let json = serde_json::to_value(&bytes).unwrap();
        assert_eq!(json, serde_json::json!("AAH+/w=="));
        assert_eq!(serde_json::from_value::<Bytes>(json).unwrap(), bytes);
        let wrong = serde_json::from_value::<Bytes>(serde_json::json!("%%"));
        assert!(
            wrong
                .unwrap_err()
                .to_string()
                .contains("not bytes in base64")
        );
    }
}
