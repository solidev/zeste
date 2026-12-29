//! A user's key and their groups' keys, whatever the application's user
//! and group models are keyed by: [`UserKey`] (an integer or a UUID) and
//! [`GroupKeys`]. What an identity holds, what grants are matched with.

use crate::key::Key;
use crate::value::Value;

/// A user's key, as the application's user model types it: an integer
/// (Django's, the default) or a UUID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UserKey {
    /// A user model keyed by an integer.
    Int(i64),
    /// A user model keyed by a UUID.
    Uuid(uuid::Uuid),
}

impl Default for UserKey {
    fn default() -> Self {
        UserKey::Int(0)
    }
}

impl UserKey {
    /// The key as a value of a query.
    pub fn value(self) -> Value {
        match self {
            UserKey::Int(id) => Value::Int(id),
            UserKey::Uuid(id) => Value::Uuid(id),
        }
    }

    /// The integer key; `None` for a UUID.
    pub fn as_i64(self) -> Option<i64> {
        match self {
            UserKey::Int(id) => Some(id),
            UserKey::Uuid(_) => None,
        }
    }

    /// The UUID key; `None` for an integer.
    pub fn as_uuid(self) -> Option<uuid::Uuid> {
        match self {
            UserKey::Uuid(id) => Some(id),
            UserKey::Int(_) => None,
        }
    }

    /// The key as the user model types it (`UserId`, `i64`, `Uuid`):
    /// `None` when it is of another type than `K`'s.
    pub fn key<K: Key>(self) -> Option<K> {
        match self {
            UserKey::Int(id) => K::from_json(&serde_json::Value::from(id)),
            UserKey::Uuid(id) => K::from_json(&serde_json::Value::from(id.to_string())),
        }
    }

    /// The user's key from a model's key: `None` for a key that is
    /// neither an integer nor a UUID (a text).
    pub fn of<K: Key>(key: &K) -> Option<UserKey> {
        match key.value() {
            Value::Int(id) => Some(UserKey::Int(id)),
            Value::Uuid(id) => Some(UserKey::Uuid(id)),
            _ => None,
        }
    }

    /// The key read back from its text (a token's, a cache's): an integer
    /// when it is one, a UUID otherwise.
    pub fn parse(text: &str) -> Option<UserKey> {
        match text.parse::<i64>() {
            Ok(id) => Some(UserKey::Int(id)),
            Err(_) => uuid::Uuid::parse_str(text).ok().map(UserKey::Uuid),
        }
    }
}

impl std::fmt::Display for UserKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UserKey::Int(id) => write!(f, "{id}"),
            UserKey::Uuid(id) => write!(f, "{id}"),
        }
    }
}

impl From<i64> for UserKey {
    fn from(id: i64) -> Self {
        UserKey::Int(id)
    }
}

impl From<uuid::Uuid> for UserKey {
    fn from(id: uuid::Uuid) -> Self {
        UserKey::Uuid(id)
    }
}

/// The keys of a user's groups, as the application's group model types
/// them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GroupKeys {
    /// Groups keyed by integers.
    Int(Vec<i64>),
    /// Groups keyed by UUIDs.
    Uuid(Vec<uuid::Uuid>),
}

impl Default for GroupKeys {
    fn default() -> Self {
        GroupKeys::Int(Vec::new())
    }
}

/// No group: what nobody signed in holds.
pub(crate) static NO_GROUP: GroupKeys = GroupKeys::Int(Vec::new());

impl GroupKeys {
    /// No key.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many keys.
    pub fn len(&self) -> usize {
        match self {
            GroupKeys::Int(keys) => keys.len(),
            GroupKeys::Uuid(keys) => keys.len(),
        }
    }

    /// The keys as one value, for `= ANY($1)`.
    pub fn array(&self) -> Value {
        match self {
            GroupKeys::Int(keys) => Value::IntArray(keys.clone()),
            GroupKeys::Uuid(keys) => Value::Array(keys.iter().map(|k| Value::Uuid(*k)).collect()),
        }
    }

    /// Each key as a value of a query.
    pub fn values(&self) -> Vec<Value> {
        match self {
            GroupKeys::Int(keys) => keys.iter().map(|k| Value::Int(*k)).collect(),
            GroupKeys::Uuid(keys) => keys.iter().map(|k| Value::Uuid(*k)).collect(),
        }
    }

    /// The integer keys; `None` for UUIDs.
    pub fn as_i64(&self) -> Option<&[i64]> {
        match self {
            GroupKeys::Int(keys) => Some(keys),
            GroupKeys::Uuid(_) => None,
        }
    }

    /// The keys of a group model's rows (`UserKey::of` for each): the
    /// variant of the first; text keys left out.
    pub fn of<K: Key>(keys: impl IntoIterator<Item = K>) -> GroupKeys {
        let mut ints = Vec::new();
        let mut uuids = Vec::new();
        for key in keys {
            match UserKey::of(&key) {
                Some(UserKey::Int(id)) => ints.push(id),
                Some(UserKey::Uuid(id)) => uuids.push(id),
                None => {}
            }
        }
        match uuids.is_empty() {
            true => GroupKeys::Int(ints),
            false => GroupKeys::Uuid(uuids),
        }
    }
}

impl From<Vec<i64>> for GroupKeys {
    fn from(keys: Vec<i64>) -> Self {
        GroupKeys::Int(keys)
    }
}

impl From<Vec<uuid::Uuid>> for GroupKeys {
    fn from(keys: Vec<uuid::Uuid>) -> Self {
        GroupKeys::Uuid(keys)
    }
}

/// A key a user or group model may have: an integer or a UUID, raw or
/// typed by its table (`UserId`). What zeste-auth and the identity read
/// a user's key as.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the key of a user or group model",
    label = "a user or group model is keyed by an `i64` or a `Uuid` (raw, or typed by its table)"
)]
pub trait UserKeyed: Key + Copy {
    /// The key, as an identity holds it.
    fn user_key(self) -> UserKey;
    /// The key from an identity's: `None` when it is of the other kind.
    fn from_user_key(key: UserKey) -> Option<Self>;
}

impl UserKeyed for i64 {
    fn user_key(self) -> UserKey {
        UserKey::Int(self)
    }
    fn from_user_key(key: UserKey) -> Option<Self> {
        key.as_i64()
    }
}

impl UserKeyed for uuid::Uuid {
    fn user_key(self) -> UserKey {
        UserKey::Uuid(self)
    }
    fn from_user_key(key: UserKey) -> Option<Self> {
        key.as_uuid()
    }
}

/// Sent as the integer or the UUID it holds.
impl crate::value::ToValue for UserKey {
    fn to_value(self) -> Value {
        self.value()
    }
}

/// A column of users' keys (zeste-auth's `user_id`): a `bigint` as
/// declared; the application's domain makes it a `uuid` for a user model
/// keyed by one.
impl crate::sql_type::SqlType for UserKey {
    const SQL: &'static str = "bigint";
}

#[cfg(feature = "postgres")]
mod postgres {
    use std::error::Error;

    use bytes::BytesMut;
    use postgres_types::{FromSql, IsNull, ToSql, Type, to_sql_checked};

    use super::UserKey;

    type Boxed = Box<dyn Error + Sync + Send>;

    /// Read from a `bigint` or a `uuid` column, whichever the table has.
    impl<'a> FromSql<'a> for UserKey {
        fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
            match *ty {
                Type::UUID => uuid::Uuid::from_sql(ty, raw).map(UserKey::Uuid),
                _ => i64::from_sql(ty, raw).map(UserKey::Int),
            }
        }

        fn accepts(ty: &Type) -> bool {
            <i64 as FromSql>::accepts(ty) || <uuid::Uuid as FromSql>::accepts(ty)
        }
    }

    impl ToSql for UserKey {
        fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
            match self {
                UserKey::Int(id) => id.to_sql(ty, out),
                UserKey::Uuid(id) => id.to_sql(ty, out),
            }
        }

        fn accepts(ty: &Type) -> bool {
            <i64 as ToSql>::accepts(ty) || <uuid::Uuid as ToSql>::accepts(ty)
        }

        to_sql_checked!();
    }
}

/// As JSON: a number, or a UUID's text.
impl serde::Serialize for UserKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            UserKey::Int(id) => serializer.serialize_i64(*id),
            UserKey::Uuid(id) => id.serialize(serializer),
        }
    }
}

/// Read back from its text: [`UserKey::parse`].
impl std::str::FromStr for UserKey {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        UserKey::parse(text).ok_or_else(|| format!("{text}: not a user's key"))
    }
}

/// `identity.id == 7`: an integer key compared with an integer.
impl PartialEq<i64> for UserKey {
    fn eq(&self, other: &i64) -> bool {
        *self == UserKey::Int(*other)
    }
}

impl FromIterator<i64> for GroupKeys {
    fn from_iter<I: IntoIterator<Item = i64>>(keys: I) -> Self {
        GroupKeys::Int(keys.into_iter().collect())
    }
}

impl FromIterator<uuid::Uuid> for GroupKeys {
    fn from_iter<I: IntoIterator<Item = uuid::Uuid>>(keys: I) -> Self {
        GroupKeys::Uuid(keys.into_iter().collect())
    }
}

/// A request's user as a value of a raw user key's column
/// (`Book::author_id().eq(user.id)`, `author_id` an `i64` or a `Uuid`).
macro_rules! user_key_operand {
    ($($raw:ty),*) => {$(
        impl crate::path::Operand<$raw> for UserKey {
            type Null = crate::path::NotNull;
            fn into_expr(self) -> crate::expr::Expr {
                crate::expr::Expr::Lit(self.value())
            }
        }
    )*};
}
user_key_operand!(i64, uuid::Uuid);

/// `7`, an integer literal: a user's integer key.
impl From<i32> for UserKey {
    fn from(id: i32) -> Self {
        UserKey::Int(i64::from(id))
    }
}
