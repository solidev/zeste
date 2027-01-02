//! A typed key: `StationId` holds a station's key (an `i64`, a `Uuid`, a
//! text) and is not a wagon's. It is typed by its table, not by its
//! model: `Id<TableKey<HASH, i64>>`, `HASH` the table's name hashed
//! ([`table_hash`](zeste_query::table_hash)), the same type in every crate. A key
//! declared where its model cannot be seen (a model of a crate above,
//! `zeste::table_key!("network_station")`) is the model's key, and one
//! table's key given for another's is a compile error.

use std::cmp::Ordering;
use std::error::Error;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::str::FromStr;

use bytes::BytesMut;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};
use zeste_query::{Key, KeyKind, KeyTag, ToValue, TypedKey, Value};

/// The key of a table: what its model's key field, and the fields that
/// point to it, hold. Written, read, sent and compared as the key it holds.
pub struct Id<T: KeyTag>(T::Raw, PhantomData<fn() -> T>);

impl<T: KeyTag> Id<T> {
    /// The key `raw`: what a key read elsewhere (a file, another
    /// system) is said to be.
    pub const fn new(raw: T::Raw) -> Self {
        Id(raw, PhantomData)
    }

    /// The key it holds.
    pub fn raw(&self) -> &T::Raw {
        &self.0
    }

    /// The key it holds, taken.
    pub fn into_raw(self) -> T::Raw {
        self.0
    }
}

impl<T: KeyTag> Clone for Id<T> {
    fn clone(&self) -> Self {
        Id(self.0.clone(), PhantomData)
    }
}
impl<T: KeyTag> Copy for Id<T> where T::Raw: Copy {}
impl<T: KeyTag> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T: KeyTag> Eq for Id<T> {}
impl<T: KeyTag> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl<T: KeyTag> PartialOrd for Id<T>
where
    T::Raw: Ord,
{
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<T: KeyTag> Ord for Id<T>
where
    T::Raw: Ord,
{
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}
/// As the key it holds: `3`, not `Id(3)`.
impl<T: KeyTag> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: KeyTag> fmt::Display for Id<T>
where
    T::Raw: fmt::Display,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: KeyTag> FromStr for Id<T> {
    type Err = InvalidKey;
    fn from_str(text: &str) -> Result<Self, InvalidKey> {
        T::Raw::parse(text).map(Id::new).ok_or(InvalidKey)
    }
}
/// What a partial row gives a key it did not read.
impl<T: KeyTag> Default for Id<T>
where
    T::Raw: Default,
{
    fn default() -> Self {
        Id::new(T::Raw::default())
    }
}

/// A text that is not a key of the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidKey;

impl fmt::Display for InvalidKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a key")
    }
}
impl Error for InvalidKey {}

impl<T: KeyTag> Serialize for Id<T>
where
    T::Raw: Serialize,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}
impl<'de, T: KeyTag> Deserialize<'de> for Id<T>
where
    T::Raw: Deserialize<'de>,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::Raw::deserialize(deserializer).map(Id::new)
    }
}

impl<T: KeyTag<Raw = String>> zeste_query::text_search::SearchedText for Id<T> {}

impl<T: KeyTag> ToValue for Id<T> {
    fn to_value(self) -> Value {
        self.0.value()
    }
}

impl<T: KeyTag + 'static> Key for Id<T> {
    const KIND: KeyKind = <T::Raw as Key>::KIND;
    const SQL_TYPE: &'static str = <T::Raw as Key>::SQL_TYPE;
    const SQL_ARRAY_TYPE: &'static str = <T::Raw as Key>::SQL_ARRAY_TYPE;
    const TABLE: Option<u64> = Some(T::TABLE);
    fn parse(text: &str) -> Option<Self> {
        T::Raw::parse(text).map(Id::new)
    }
    fn from_json(value: &serde_json::Value) -> Option<Self> {
        T::Raw::from_json(value).map(Id::new)
    }
    fn to_json(&self) -> serde_json::Value {
        self.0.to_json()
    }
    fn value(&self) -> Value {
        self.0.value()
    }
    fn schema() -> serde_json::Value {
        let mut schema = T::Raw::schema();
        schema[zeste_query::KEY_TABLE] = serde_json::json!(T::TABLE);
        schema
    }
    fn array(keys: Vec<Self>) -> Value {
        T::Raw::array(keys.into_iter().map(Id::into_raw).collect())
    }
}

/// A user or group model's typed key (`UserId`): what its raw key is.
impl<T: KeyTag + 'static> zeste_query::UserKeyed for Id<T>
where
    T::Raw: zeste_query::UserKeyed,
{
    fn user_key(self) -> zeste_query::UserKey {
        self.0.user_key()
    }
    fn from_user_key(key: zeste_query::UserKey) -> Option<Self> {
        T::Raw::from_user_key(key).map(Id::new)
    }
}

impl<T: KeyTag + 'static> TypedKey for Id<T> {
    type Raw = T::Raw;
}

/// A typed key is cast as the raw key it holds.
impl<T: KeyTag> zeste_query::SqlType for Id<T>
where
    T::Raw: zeste_query::SqlType,
{
    const SQL: &'static str = <T::Raw as zeste_query::SqlType>::SQL;
}

/// A typed key held in a JSON column (`storages: Vec<StorageId>`): its
/// raw key's text cast back, compared with its own model's keys only.
impl<T: KeyTag> zeste_query::JsonPaths for Id<T>
where
    T::Raw: zeste_query::SqlType,
{
    type At<N: zeste_query::Nullity> = zeste_query::Typed<Id<T>, N>;
    fn node<N: zeste_query::Nullity>(at: zeste_query::JsonAt<Self, N>) -> Self::At<N> {
        at.scalar()
    }
}

/// A typed key keys a map held in a JSON column as its raw key's text.
impl<T: KeyTag> zeste_query::JsonKey for Id<T>
where
    T::Raw: zeste_query::JsonKey,
{
    fn key_text(&self) -> String {
        self.raw().key_text()
    }
}

/// A bulk write sends an array of typed keys as its raw keys' text.
impl<T: KeyTag> zeste_query::ArrayText for Id<T> where T::Raw: zeste_query::ArrayText {}

type Boxed = Box<dyn Error + Sync + Send>;

impl<'a, T: KeyTag> FromSql<'a> for Id<T>
where
    T::Raw: FromSql<'a>,
{
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Boxed> {
        T::Raw::from_sql(ty, raw).map(Id::new)
    }
    fn accepts(ty: &Type) -> bool {
        <T::Raw as FromSql>::accepts(ty)
    }
}

impl<T: KeyTag> ToSql for Id<T>
where
    T::Raw: ToSql,
{
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, Boxed> {
        self.0.to_sql(ty, out)
    }
    fn accepts(ty: &Type) -> bool {
        <T::Raw as ToSql>::accepts(ty)
    }
    to_sql_checked!();
}

/// A typed key read as the key it holds: a row of `(i64,)` reads a
/// `select(Station::id())`. What it gives is no longer a station's.
macro_rules! read_raw {
    ($($raw:ty),*) => {$(
        impl<T: KeyTag<Raw = $raw>> zeste_query::ReadAs<Id<T>> for $raw {}
        impl<T: KeyTag<Raw = $raw>> zeste_query::ReadAs<Id<T>> for Option<$raw> {}
    )*};
}
read_raw!(i16, i32, i64, String, zeste_query::uuid::Uuid);

/// A typed key compared with a raw one, as a test writes it:
/// `assert_eq!(station.id, 1)`.
macro_rules! compare_raw {
    ($($raw:ty),*) => {$(
        impl<T: KeyTag<Raw = $raw>> PartialEq<$raw> for Id<T> {
            fn eq(&self, other: &$raw) -> bool {
                self.0 == *other
            }
        }
        impl<T: KeyTag<Raw = $raw>> PartialOrd<$raw> for Id<T> {
            fn partial_cmp(&self, other: &$raw) -> Option<Ordering> {
                self.0.partial_cmp(other)
            }
        }
    )*};
}
compare_raw!(i16, i32, i64, String, zeste_query::uuid::Uuid);

/// A column or an expression of a raw key (a key declared by its table's
/// name, which the code does not type: `#[fk(table = "…")]`) compared
/// with a typed key's: it may hold that model's keys; another model's
/// typed key may not. The typed key on the left: the other way, the raw
/// column's `Compared` is the standard library's, which only zeste-query
/// could extend.
macro_rules! raw_compared {
    ($($raw:ty),*) => {$(
        impl<T: KeyTag<Raw = $raw>, N: zeste_query::Nullity> zeste_query::Compared<Id<T>> for zeste_query::Path<$raw, N> {
            fn into_compared(self) -> zeste_query::Expr {
                zeste_query::Operand::<$raw>::into_expr(self)
            }
        }
        impl<T: KeyTag<Raw = $raw>, N: zeste_query::Nullity> zeste_query::Compared<Id<T>> for zeste_query::Typed<$raw, N> {
            fn into_compared(self) -> zeste_query::Expr {
                zeste_query::Operand::<$raw>::into_expr(self)
            }
        }
    )*};
}
raw_compared!(i64, String, zeste_query::uuid::Uuid);

/// A raw key (`3`, a key read from JSON or from a key declared by its
/// table's name) as a value of a typed key's column: it may be that
/// model's. Another model's typed key may not: `Station::id().eq(wagon.id)`
/// does not compile, `Station::id().eq(3)` does.
macro_rules! raw_operand {
    ($($raw:ty),*) => {$(
        impl<T: KeyTag<Raw = i64>> zeste_query::Operand<Id<T>> for $raw {
            type Null = zeste_query::NotNull;
            fn into_expr(self) -> zeste_query::Expr {
                zeste_query::Expr::Lit(Value::Int(i64::from(self)))
            }
        }
    )*};
}
raw_operand!(i64, i32);

impl<T: KeyTag<Raw = String>> zeste_query::Operand<Id<T>> for String {
    type Null = zeste_query::NotNull;
    fn into_expr(self) -> zeste_query::Expr {
        zeste_query::Expr::Lit(Value::Text(self))
    }
}
impl<T: KeyTag<Raw = String>> zeste_query::Operand<Id<T>> for &str {
    type Null = zeste_query::NotNull;
    fn into_expr(self) -> zeste_query::Expr {
        zeste_query::Expr::Lit(Value::Text(self.to_owned()))
    }
}
impl<T: KeyTag<Raw = zeste_query::uuid::Uuid>> zeste_query::Operand<Id<T>>
    for zeste_query::uuid::Uuid
{
    type Null = zeste_query::NotNull;
    fn into_expr(self) -> zeste_query::Expr {
        zeste_query::Expr::Lit(Value::Uuid(self))
    }
}

/// A request's user (`identity.id`) as a value of a user model's typed
/// key: `Reservation::booked_by_id().eq(user.id)`. Its kind (integer or
/// UUID) is the user model's, which zeste-auth reads it from.
impl<T: KeyTag> zeste_query::Operand<Id<T>> for zeste_query::UserKey
where
    T::Raw: zeste_query::UserKeyed,
{
    type Null = zeste_query::NotNull;
    fn into_expr(self) -> zeste_query::Expr {
        zeste_query::Expr::Lit(self.value())
    }
}

/// The raw key: `let id: i64 = station.id.into()`.
macro_rules! into_raw {
    ($($raw:ty),*) => {$(
        impl<T: KeyTag<Raw = $raw>> From<Id<T>> for $raw {
            fn from(id: Id<T>) -> $raw {
                id.0
            }
        }
    )*};
}
into_raw!(i16, i32, i64, String, zeste_query::uuid::Uuid);

/// A typed key as a value of a raw key's column (a key declared by its
/// table's name): that column may hold the model's keys.
macro_rules! typed_operand_of_raw {
    ($($raw:ty),*) => {$(
        impl<T: KeyTag<Raw = $raw>> zeste_query::Operand<$raw> for Id<T> {
            type Null = zeste_query::NotNull;
            fn into_expr(self) -> zeste_query::Expr {
                zeste_query::Expr::Lit(self.0.value())
            }
        }
    )*};
}
typed_operand_of_raw!(i64, String, zeste_query::uuid::Uuid);

/// A raw key given where a typed key is expected (a loader's keys, a
/// link's ends, a tree's start): it may be that table's. Another table's
/// typed key may not.
macro_rules! raw_key_for {
    ($($raw:ty),*) => {$(
        impl<T: KeyTag<Raw = $raw>> zeste_query::KeyFor<Id<T>> for $raw {
            fn into_key(self) -> Id<T> {
                Id::new(self)
            }
        }
        impl<T: KeyTag<Raw = $raw>> zeste_query::tree::SelectedKey<Id<T>> for $raw {}
        impl<T: KeyTag<Raw = $raw>> zeste_query::tree::SelectedKey<Id<T>> for Option<$raw> {}
    )*};
}
raw_key_for!(i16, i32, i64, String, zeste_query::uuid::Uuid);
