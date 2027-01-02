//! The type of a model's primary key: an integer (the default), a UUID,
//! a text. What zeste does with a key whatever its type: read it from a
//! URL or a JSON body, write it as a value of a query, compare a column
//! with it.

use std::fmt::Debug;
use std::hash::Hash;

use crate::meta::Model;
use crate::path::Operand;
use crate::value::Value;

/// A type a primary key can have.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a primary key",
    label = "a key is an integer, a `Uuid` or a `String`"
)]
pub trait Key: Clone + Eq + Hash + Debug + Send + Sync + 'static + Operand<Self> {
    /// What the database makes when nothing gives the key.
    const KIND: KeyKind;
    /// Its PostgreSQL type, as a key that points to it is written.
    const SQL_TYPE: &'static str;
    /// The PostgreSQL type of an array of it (`bigint[]`).
    const SQL_ARRAY_TYPE: &'static str;
    /// For a typed key: the table it is a key of, hashed
    /// ([`table_hash`]). A raw key is any table's.
    const TABLE: Option<u64> = None;
    /// The key in a URL (`/stations/12`): `None` when it cannot be one,
    /// which is a 404.
    fn parse(text: &str) -> Option<Self>;
    /// The key in a JSON body (`"station": 12`).
    fn from_json(value: &serde_json::Value) -> Option<Self>;
    /// The key as JSON, as an answer sends it.
    fn to_json(&self) -> serde_json::Value;
    /// The key as a value of a query.
    fn value(&self) -> Value;
    /// Its JSON schema, for the `{id}` of an OpenAPI document.
    fn schema() -> serde_json::Value;
    /// Several keys as one value, for `= ANY($1)`.
    fn array(keys: Vec<Self>) -> Value {
        Value::Array(keys.iter().map(Key::value).collect())
    }
}

/// How a key is made when a row is inserted without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// By the database: an identity column.
    Integer,
    /// By zeste (a version 7, ordered by time) or by the database
    /// (`gen_random_uuid()`), as the application chooses: [`UuidKeys`].
    Uuid,
    /// By the application: a text key is always given.
    Given,
}

/// A model whose key has a type zeste knows: what the `Model` derive adds.
pub trait Keyed: Model {
    /// The key as the code holds it: its raw type (`i64`), or the key
    /// typed by its table (`StationId`, which holds an `i64`).
    type Key: Key;
    /// The key's raw type: what a typed key holds, what the database
    /// stores.
    type Raw: Key;
    /// This object's key.
    fn key(&self) -> Self::Key;
}

/// The key type of a model: `KeyOf<Station>` is `StationId` when the
/// model's key field is its alias, an `i64` when it is raw. What a helper
/// generic over models names.
pub type KeyOf<M> = <M as Keyed>::Key;

/// The raw type of a model's key: `RawKeyOf<Station>` is an `i64`, whether
/// its key is typed (`StationId`) or not.
pub type RawKeyOf<M> = <M as Keyed>::Raw;

macro_rules! integer_key {
    ($($int:ident),*) => {$(
        impl Key for $int {
            const KIND: KeyKind = KeyKind::Integer;
            const SQL_TYPE: &'static str = integer_key!(@sql $int);
            const SQL_ARRAY_TYPE: &'static str = integer_key!(@array $int);
            fn parse(text: &str) -> Option<Self> {
                text.parse().ok()
            }
            fn from_json(value: &serde_json::Value) -> Option<Self> {
                value.as_i64().and_then(|n| Self::try_from(n).ok())
            }
            fn to_json(&self) -> serde_json::Value {
                serde_json::Value::from(*self)
            }
            fn value(&self) -> Value {
                Value::Int(i64::from(*self))
            }
            fn schema() -> serde_json::Value {
                serde_json::json!({ "type": "integer" })
            }
            fn array(keys: Vec<Self>) -> Value {
                Value::IntArray(keys.into_iter().map(i64::from).collect())
            }
        }
    )*};
    (@sql i16) => { "smallint" };
    (@sql i32) => { "integer" };
    (@sql i64) => { "bigint" };
    (@array i16) => { "smallint[]" };
    (@array i32) => { "integer[]" };
    (@array i64) => { "bigint[]" };
}
integer_key!(i16, i32, i64);

impl Key for String {
    const KIND: KeyKind = KeyKind::Given;
    const SQL_TYPE: &'static str = "text";
    const SQL_ARRAY_TYPE: &'static str = "text[]";
    fn parse(text: &str) -> Option<Self> {
        Some(text.to_owned())
    }
    fn from_json(value: &serde_json::Value) -> Option<Self> {
        value.as_str().map(str::to_owned)
    }
    fn to_json(&self) -> serde_json::Value {
        serde_json::Value::from(self.as_str())
    }
    fn value(&self) -> Value {
        Value::Text(self.clone())
    }
    fn schema() -> serde_json::Value {
        serde_json::json!({ "type": "string" })
    }
    fn array(keys: Vec<Self>) -> Value {
        Value::TextArray(keys)
    }
}

impl Key for uuid::Uuid {
    const KIND: KeyKind = KeyKind::Uuid;
    const SQL_TYPE: &'static str = "uuid";
    const SQL_ARRAY_TYPE: &'static str = "uuid[]";
    fn parse(text: &str) -> Option<Self> {
        uuid::Uuid::parse_str(text).ok()
    }
    fn from_json(value: &serde_json::Value) -> Option<Self> {
        value.as_str().and_then(Self::parse)
    }
    fn to_json(&self) -> serde_json::Value {
        serde_json::Value::from(self.to_string())
    }
    fn value(&self) -> Value {
        Value::Uuid(*self)
    }
    fn schema() -> serde_json::Value {
        serde_json::json!({ "type": "string", "format": "uuid" })
    }
}

impl crate::value::ToValue for uuid::Uuid {
    fn to_value(self) -> Value {
        Value::Uuid(self)
    }
}

/// Who makes the UUID keys of the application's models: zeste (version 7,
/// the default) or the database (`gen_random_uuid()`). One choice for the
/// whole application (`Application::uuid_keys`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UuidKeys {
    /// zeste makes them: version 7, ordered by time.
    #[default]
    Zeste,
    /// The database makes them (`gen_random_uuid()`).
    Database,
}

/// A letter of a column's name, as a type: a key column's name is a
/// tuple of them (`(Ch<'i'>, Ch<'d'>)`), what [`ColumnValue`] is
/// implemented for. For the derives: a serializer names the type of its
/// model's key columns through it.
#[doc(hidden)]
pub struct Ch<const C: char>;

/// The type of the column `Name` of a model (a tuple of [`Ch`]), without
/// its `Option`: what a field generated from the model is typed by where
/// the model's own type may not be in scope (`#[zeste::serializer]`,
/// `#[zeste::input]`). The `Model` derive implements it for each key
/// column and each column whose type is not written the same everywhere.
#[doc(hidden)]
pub trait ColumnValue<Name> {
    type Value;
}

/// The type of the column `Name` of the model `M`, without its `Option`:
/// a generated field's type, as `cargo doc` shows it.
#[doc(hidden)]
pub type ColumnType<M, Name> = <M as ColumnValue<Name>>::Value;

/// [`ColumnType`] for a key column: the same type, under a name the
/// `Input` derive reads as a key's (a text key's `max_length` is its
/// length).
#[doc(hidden)]
pub type KeyType<M, Name> = <M as ColumnValue<Name>>::Value;

/// The type of the key column `Name` of a model (a tuple of [`Ch`]): its
/// key, or a key to another model. A [`ColumnValue`] that is a key.
#[doc(hidden)]
pub trait KeyColumn<Name> {
    type Key: Key;
}

impl<M: ColumnValue<Name>, Name> KeyColumn<Name> for M
where
    M::Value: Key,
{
    type Key = M::Value;
}

/// What an `Id` is typed by: the table its keys are of, and their raw
/// type. A [`TableKey`], the same type in every crate that names the
/// table: a key declared where the model cannot be seen
/// (`#[fk(table = "…")]`, a model of a crate above) is the model's.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not what an `Id` is typed by: name a model's key (`StationId`) or a table's (`zeste::table_key!(\"network_station\")`)"
)]
pub trait KeyTag: 'static {
    /// The raw key: what the database stores.
    type Raw: Key;
    /// The table, hashed ([`table_hash`]).
    const TABLE: u64;
}

/// The keys of a table, held as `Raw`s: what a model's key alias
/// (`StationId`) and `zeste::table_key!` name. `TABLE` is the table's name
/// hashed (FNV-1a, [`table_hash`]): the same type in every crate, and a
/// short one, where the name would be long.
pub struct TableKey<const TABLE: u64, Raw>(std::marker::PhantomData<fn() -> Raw>);

impl<const TABLE: u64, Raw: Key> KeyTag for TableKey<TABLE, Raw> {
    type Raw = Raw;
    const TABLE: u64 = TABLE;
}

/// The mark a typed key's JSON schema carries: its table, hashed. The
/// OpenAPI document makes it the resource the key names (`x-resource`).
#[doc(hidden)]
pub const KEY_TABLE: &str = "x-zeste-table";

/// What a [`TableKey`] is typed by: the table's name hashed (FNV-1a, 64
/// bits). The derives compute it; `zeste check` compares a typed key's with
/// the table its `#[fk]` points to.
pub const fn table_hash(table: &str) -> u64 {
    let bytes = table.as_bytes();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    hash
}

/// A key typed by its table (`StationId`), and the raw key it holds:
/// what [`Path::raw`](crate::Path::raw) gives the column as.
pub trait TypedKey: Key {
    /// The raw key it holds (`i64`).
    type Raw: Key;
}

/// What can be given where a key of type `K` is expected: a `K`, or the
/// raw key a typed `K` holds (`3`, an `i64` read elsewhere). A raw key
/// goes anywhere; a typed key only to its table: another table's typed
/// key is not a `KeyFor` this one. What the loaders, the links and the
/// trees take.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a `{K}`, nor the raw key one holds",
    label = "a key of another table, or not a key",
    note = "give a key of that table, or a raw key (`3`, an `i64`); a key of another table crosses only explicitly: `Id::new(other.into_raw())`"
)]
pub trait KeyFor<K>: Sized {
    /// The key, as a `K`.
    fn into_key(self) -> K;
}

impl<K: Key> KeyFor<K> for K {
    fn into_key(self) -> K {
        self
    }
}
